import {useCallback, useEffect, useRef, useState} from 'react';
import {api} from './api';

/** Runs `callback` now and then every `ms` while the page is visible. */
export function usePolling(callback, ms, deps = []) {
  const saved = useRef(callback);
  saved.current = callback;
  useEffect(() => {
    let timer;
    const tick = () => { if (document.visibilityState !== 'hidden') saved.current(); };
    tick();
    timer = setInterval(tick, ms);
    const onVisible = () => { if (document.visibilityState === 'visible') saved.current(); };
    document.addEventListener('visibilitychange', onVisible);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', onVisible); };
  }, [ms, ...deps]);
}

/** Loads an API resource, with optional polling. Returns {data, error, reload, setData}. */
export function useResource(path, {poll = 0, enabled = true} = {}) {
  const [data, setData] = useState(null);
  const [error, setError] = useState('');
  // A slow answer for an earlier path (another day or filter) must not replace the current one.
  const current = useRef(path);
  current.current = path;
  const reload = useCallback(async () => {
    if (!enabled || !path) return;
    try { const result = await api(path); if (current.current === path) { setData(result); setError(''); } }
    catch (e) { if (current.current === path) setError(e.message); }
  }, [path, enabled]);
  useEffect(() => { setData(null); }, [path]);
  usePolling(reload, poll || 24 * 3600 * 1000, [reload]);
  return {data, error, reload, setData};
}

/** Whether the page fills the screen, and a way to ask for it. Browsers allow it only right after a
 * touch or key press. The answer follows the browser, so a "Full screen" button hides once it works. */
export function useFullscreen() {
  const [full, setFull] = useState(() => Boolean(document.fullscreenElement));
  useEffect(() => {
    const changed = () => setFull(Boolean(document.fullscreenElement));
    document.addEventListener('fullscreenchange', changed);
    return () => document.removeEventListener('fullscreenchange', changed);
  }, []);
  const enter = useCallback(() => {
    if (!document.fullscreenElement && document.documentElement.requestFullscreen) document.documentElement.requestFullscreen().catch(() => {});
  }, []);
  return {full, possible: Boolean(document.documentElement.requestFullscreen), enter};
}

/** Wraps an async action with a busy flag and error message, for buttons and forms. */
export function useAction() {
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const pending = useRef(false);
  const run = useCallback(async (action, success = '') => {
    if (pending.current) return false;
    pending.current = true;
    setBusy(true);
    try { await action(); setMessage(success); return true; }
    catch (e) { setMessage(e.message); return false; }
    finally { pending.current = false; setBusy(false); }
  }, []);
  return {busy, message, setMessage, run};
}

/** A list of values kept in localStorage, used for guests' recent orders and reservations. */
export function useStoredList(key) {
  const read = () => { try { return JSON.parse(localStorage.getItem(key)) || []; } catch { return []; } };
  const [list, setList] = useState(read);
  const update = useCallback(next => {
    setList(previous => {
      const value = typeof next === 'function' ? next(previous) : next;
      localStorage.setItem(key, JSON.stringify(value));
      return value;
    });
  }, [key]);
  return [list, update];
}
