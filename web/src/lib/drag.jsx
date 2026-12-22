import React, {useEffect, useRef, useState} from 'react';

// Drag and drop for fingers and mice alike. With a mouse a card moves once dragged a few pixels;
// with a finger or pen it is picked up after a short hold, so a quick swipe still scrolls the
// page. Drop zones are any element with data-drop="key". Buttons, links and fields inside a card
// keep working as before, and everything that can be dragged can also be done with a button.

const HOLD_MS = 280;
const SLOP = 8;
const INTERACTIVE = 'button, a, input, select, textarea, label, summary, [role="switch"]';

/** `source(id, label)` goes on what can be dragged, `zone(key)` on where it can be dropped, and
 * `ghost` is rendered once, anywhere. `onDrop(id, key)` runs when a card lands on another zone. */
export function useDragDrop(onDrop) {
  const [drag, setDrag] = useState(null);
  const pending = useRef(null);
  const dropRef = useRef(onDrop);
  dropRef.current = onDrop;

  useEffect(() => () => pending.current?.stop(), []);

  function begin(event, id, label, origin) {
    if (event.button !== 0 || event.target.closest(INTERACTIVE)) return;
    pending.current?.stop();
    const touch = event.pointerType !== 'mouse';
    const start = {x: event.clientX, y: event.clientY};
    let active = null;
    let timer = null;

    const zoneAt = (x, y) => document.elementFromPoint(x, y)?.closest('[data-drop]')?.getAttribute('data-drop') || null;
    const pick = (x, y) => {
      active = {id, label, origin, x, y, over: zoneAt(x, y)};
      setDrag(active);
      document.body.classList.add('dragging');
      if (touch) navigator.vibrate?.(15);
    };
    const move = e => {
      if (e.pointerId !== event.pointerId) return;
      const far = Math.hypot(e.clientX - start.x, e.clientY - start.y) > SLOP;
      if (!active) {
        if (!far) return;
        if (touch) return stop(); // Moved before the hold ended: the finger is scrolling.
        pick(e.clientX, e.clientY);
      }
      active = {...active, x: e.clientX, y: e.clientY, over: zoneAt(e.clientX, e.clientY)};
      setDrag(active);
    };
    const up = e => {
      if (e.pointerId !== event.pointerId) return;
      const landed = active;
      stop();
      if (landed?.over && landed.over !== landed.origin) dropRef.current(landed.id, landed.over);
      if (landed) {
        // The click that follows a drop is not a tap on what lay under the finger.
        const swallow = c => { c.stopPropagation(); c.preventDefault(); };
        window.addEventListener('click', swallow, {capture: true, once: true});
        setTimeout(() => window.removeEventListener('click', swallow, {capture: true}), 50);
      }
    };
    // While a card is held the page must not scroll under the finger.
    const hold = e => { if (active) e.preventDefault(); };
    const menu = e => e.preventDefault();
    function stop() {
      clearTimeout(timer);
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', cancel);
      window.removeEventListener('touchmove', hold);
      window.removeEventListener('contextmenu', menu);
      document.body.classList.remove('dragging');
      pending.current = null;
      if (active) setDrag(null);
      active = null;
    }
    const cancel = e => { if (e.pointerId === event.pointerId) stop(); };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
    window.addEventListener('touchmove', hold, {passive: false});
    if (touch) {
      window.addEventListener('contextmenu', menu);
      timer = setTimeout(() => pick(start.x, start.y), HOLD_MS);
    }
    pending.current = {stop};
  }

  return {
    drag,
    source: (id, label, origin) => ({
      onPointerDown: event => begin(event, id, label, origin),
      'data-draggable': '',
      'data-lifted': drag?.id === id ? '' : undefined,
    }),
    zone: key => ({'data-drop': key, 'data-over': drag && drag.over === key && drag.origin !== key ? '' : undefined}),
    ghost: drag && <div className="drag-ghost" style={{left: drag.x, top: drag.y}} aria-hidden="true">{drag.label}</div>,
  };
}
