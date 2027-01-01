import React, {useEffect, useMemo, useRef, useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {base, countItems, direction, isLocalAddress, money, percent, setShareOrigin, shareBase, translator} from '../lib/format';
import {usePolling, useResource} from '../lib/hooks';
import {useStaffBrand} from '../lib/brand';
import {Code, Stepper} from './CheckoutScreen';
import ConnectionBar from '../components/ConnectionBar';
import '../styles/kiosk.css';

const READER = 'tableman_reader';
/** After this long without a touch, the kiosk asks whether the guest is still there… */
const IDLE_MS = 60 * 1000;
/** …and starts over after this many seconds without an answer. */
const ASK_SECONDS = 15;
/** The guest's number stays on the screen this long. */
const DONE_MS = 30 * 1000;
/** While a payment runs, the guest may be paying on their phone: asked only after this long. */
const PAYING_IDLE_MS = 3 * 60 * 1000;
/** Codes of the barcodes on products, for the camera. */
const FORMATS = ['ean_13', 'ean_8', 'upc_a', 'upc_e', 'code_128', 'code_39', 'itf', 'qr_code'];
/** Paid once staff confirm it: a bank transfer code. */
const staffConfirmed = method => method === 'cash' || method?.startsWith('bank:');

/** A code for one guest's order, so an order sent twice (the answer was lost) is placed once.
 * crypto.randomUUID needs a secure address, which a tablet on the Wi-Fi often does not have. */
const requestId = () => Array.from(crypto.getRandomValues(new Uint8Array(12)), b => b.toString(16).padStart(2, '0')).join('');

/** The camera reads barcodes where the browser can (Chrome on Android). */
const cameraReads = () => 'BarcodeDetector' in window && Boolean(navigator.mediaDevices?.getUserMedia);

/** Reads a barcode with the camera, then closes. */
function Camera({onCode, onClose}) {
  const video = useRef(null);
  const found = useRef(onCode);
  found.current = onCode;
  const [problem, setProblem] = useState('');
  useEffect(() => {
    let stream = null, timer = null, stopped = false;
    (async () => {
      try {
        const supported = await window.BarcodeDetector.getSupportedFormats?.() || [];
        const detector = new window.BarcodeDetector({formats: FORMATS.filter(f => !supported.length || supported.includes(f))});
        const opened = await navigator.mediaDevices.getUserMedia({video: {facingMode: 'environment'}});
        // Closed while the camera was starting: let it go at once.
        if (stopped) { opened.getTracks().forEach(track => track.stop()); return; }
        stream = opened;
        video.current.srcObject = stream;
        await video.current.play();
        const look = async () => {
          if (stopped) return;
          try {
            const codes = await detector.detect(video.current);
            if (codes.length) { found.current(codes[0].rawValue); return; }
          } catch { /* the next picture */ }
          timer = setTimeout(look, 250);
        };
        look();
      } catch {
        if (!stopped) setProblem('The camera is not available here. Hold the barcode under the scanner, or type it.');
      }
    })();
    return () => { stopped = true; clearTimeout(timer); stream?.getTracks().forEach(track => track.stop()); };
  }, []);
  return <div className="modal-backdrop" onClick={event => { if (event.target === event.currentTarget) onClose(); }}>
    <div role="dialog" aria-modal="true" aria-labelledby="kiosk-camera-title" className="kiosk-panel">
      <h2 id="kiosk-camera-title">Show the barcode to the camera</h2>
      <video ref={video} className="kiosk-camera" muted playsInline/>
      {problem && <p role="alert">{problem}</p>}
      <div className="checkout-actions"><button type="button" className="secondary" onClick={onClose}>Close</button></div>
    </div>
  </div>;
}

/**
 * The self-order kiosk (/?kiosk=1) on a touch screen in the restaurant, facing guests, like the
 * ordering machines of fast-food restaurants: touch to start, eat here or take away, choose dishes,
 * pay on the card reader, with a code on the phone or at the counter, and get a number. With
 * `scan`, the self-checkout (/?kiosk=scan): guests scan the barcodes of products, pay and get a
 * receipt. The screen starts over when nobody touches it, and staff leave it with their password.
 */
export default function Kiosk({scan = false}) {
  const me = useResource('/me');
  const settings = useResource('/kiosk');
  const checkout = useResource('/checkout');
  const readers = useResource('/terminals');
  const menu = useResource('/menu', {poll: 30000});
  const [network, setNetwork] = useState(null);
  const [step, setStep] = useState('start');
  const [fulfillment, setFulfillment] = useState('eat_in');
  const [cart, setCart] = useState([]);
  const [category, setCategory] = useState('');
  const [dish, setDish] = useState(null);
  const [count, setCount] = useState(1);
  const [order, setOrder] = useState(null);
  const [payment, setPayment] = useState(null);
  const [printing, setPrinting] = useState('');
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [lang, setLang] = useState(null);
  const [asking, setAsking] = useState(null);
  const [typed, setTyped] = useState('');
  const [camera, setCamera] = useState(false);
  const [added, setAdded] = useState(null);
  const lastTouch = useRef(Date.now());
  const request = useRef(requestId());
  // What is open now, for starting over from a timer.
  const open = useRef({});
  open.current = {order, payment};
  const scanned = useRef(() => {});
  useStaffBrand(me.data, true);

  useEffect(() => {
    api('/network').then(net => {
      if (isLocalAddress() && net.address) setShareOrigin(new URL(net.address).origin);
      setNetwork(net);
    }).catch(() => setNetwork({}));
    const touched = () => { lastTouch.current = Date.now(); };
    window.addEventListener('pointerdown', touched);
    window.addEventListener('keydown', touched);
    return () => { window.removeEventListener('pointerdown', touched); window.removeEventListener('keydown', touched); };
  }, []);

  // The screen stays on, where the browser allows it (it is let go when the page is hidden).
  useEffect(() => {
    let lock = null, gone = false;
    const take = async () => {
      if (document.visibilityState !== 'visible' || !navigator.wakeLock) return;
      try {
        const taken = await navigator.wakeLock.request('screen');
        if (gone) taken.release().catch(() => {});
        else lock = taken;
      } catch { /* not allowed here */ }
    };
    take();
    document.addEventListener('visibilitychange', take);
    return () => { gone = true; document.removeEventListener('visibilitychange', take); lock?.release().catch(() => {}); };
  }, []);

  // A barcode scanner types the code and Enter, like a keyboard: caught anywhere on the screen
  // except in a field, where the form takes it.
  useEffect(() => {
    if (!scan) return undefined;
    let code = '', last = 0;
    const onKey = event => {
      if (event.target.closest?.('input, textarea, select')) return;
      if (event.key === 'Enter') {
        // The scanner's Enter must not also press the button that has the focus.
        if (code.length >= 3) { event.preventDefault(); scanned.current(code); }
        code = '';
        return;
      }
      if (event.key.length !== 1) return;
      const now = Date.now();
      if (now - last > 100) code = '';
      code += event.key;
      last = now;
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [scan]);

  const s = settings.data || {};
  const languages = me.data?.menu_languages;
  const extra = me.data?.addons?.includes('languages') ? languages?.extra || [] : [];
  const t = useMemo(() => translator(languages, lang), [languages, lang]);
  const items = menu.data || [];
  const currency = checkout.data?.currency || me.data?.currency;
  const categories = [...new Set(items.map(item => item.category?.trim() || 'Other'))];
  const shown = categories.includes(category) ? category : categories[0];
  const find = id => items.find(item => item.id === id);
  const subtotal = cart.reduce((sum, id) => sum + (find(id)?.price || 0), 0);
  // Tax added on top of menu prices, per dish and rounded as the server does (orders.rs).
  const addedRate = me.data?.tax_added && me.data?.tax_rate > 0 ? me.data.tax_rate : 0;
  const tax = addedRate ? cart.reduce((sum, id) => sum + Math.floor(((find(id)?.price || 0) * addedRate + 5000) / 10000), 0) : 0;
  const taxName = `${me.data?.tax_label || 'Tax'} ${percent(addedRate)}`;
  const total = subtotal + tax;

  const readerList = readers.data?.readers || [];
  const reader = readerList.find(r => r.id === localStorage.getItem(READER)) || readerList[0];
  const methods = (checkout.data?.methods || []).filter(m => !m.hidden);
  const byCard = s.card && reader && methods.some(m => m.kind === 'reader');
  const codes = s.qr ? methods.filter(m => ['scan', 'phone', 'transfer'].includes(m.kind)) : [];
  const method = payment ? methods.find(m => m.id === payment.method) : null;
  const paid = payment?.status === 'paid';

  /** Starts over for the next guest; an order not paid yet, and its payment, are dropped. */
  function reset() {
    const {order: placed, payment: running} = open.current;
    (async () => {
      if (running?.status === 'pending') await api(`/terminal-payments/${running.id}/cancel`, send('POST', {})).catch(() => {});
      if (placed?.status === 'awaiting_payment') await api(`/kiosk/orders/${placed.id}/cancel`, send('POST', {})).catch(() => {});
    })();
    setStep('start'); setCart([]); setCategory(''); setDish(null); setOrder(null); setPayment(null); setPrinting('');
    setMessage(''); setAsking(null); setTyped(''); setCamera(false); setAdded(null); setLang(null);
    request.current = requestId();
    lastTouch.current = Date.now();
  }

  // Nobody touched the screen for a while: are you still there? Later while a payment is running,
  // as the guest may be paying on their phone.
  usePolling(() => {
    const idle = Date.now() - lastTouch.current;
    if (step === 'done') { if (idle > DONE_MS) reset(); return; }
    if (step !== 'start' && asking === null && idle > (step === 'paying' ? PAYING_IDLE_MS : IDLE_MS)) setAsking(ASK_SECONDS);
  }, 1000, [step, asking]);
  useEffect(() => {
    if (asking === null) return undefined;
    if (asking <= 0) { reset(); return undefined; }
    const timer = setTimeout(() => setAsking(left => (left === null ? null : left - 1)), 1000);
    return () => clearTimeout(timer);
  }, [asking]);

  async function act(action) {
    setBusy(true);
    try { await action(); } catch (e) { setMessage(e.message); } finally { setBusy(false); }
  }

  const add = (id, times = 1) => setCart(previous => [...previous, ...Array(Math.max(0, Math.min(times, 100 - previous.length))).fill(id)]);
  /** Sets how many of a dish are in the order, keeping its place in the list. */
  const setCountOf = (id, n) => setCart(previous => {
    const next = [];
    let placed = false;
    previous.forEach(other => {
      if (other !== id) next.push(other);
      else if (!placed) { placed = true; next.push(...Array(n).fill(id)); }
    });
    return next;
  });

  // Browsers allow full screen only after a touch: the first touch of the start screen asks for it.
  const fill = () => {
    if (!document.fullscreenElement && document.documentElement.requestFullscreen) document.documentElement.requestFullscreen().catch(() => {});
  };
  function begin() {
    fill();
    setMessage('');
    if (scan) setStep('scan');
    else if (s.eat_in !== false && s.takeaway !== false) setStep('where');
    else { setFulfillment(s.eat_in === false ? 'takeaway' : 'eat_in'); setStep('menu'); }
  }
  const choose = where => { setFulfillment(where); setStep('menu'); };

  /** A scanned or typed barcode: its product goes on the list. */
  scanned.current = raw => {
    const code = String(raw).trim();
    if (!code || !['start', 'scan'].includes(step)) return;
    lastTouch.current = Date.now();
    setAsking(null);
    if (step === 'start') begin();
    const item = items.find(entry => entry.barcode && entry.barcode === code);
    if (!item) { setMessage(`We do not know the barcode ${code}. Please ask a member of staff.`); return; }
    if (!item.available) { setMessage(`${t.name(item)} cannot be sold right now. Please ask a member of staff.`); return; }
    setMessage('');
    setAdded(item.id);
    add(item.id);
  };

  /** Places the order once: sent again, the server finds the one already placed. */
  async function place(pay) {
    try {
      let placed = order || await api('/kiosk/orders', send('POST', {items: cart, fulfillment, pay, scan, request_id: request.current}));
      if (pay === 'counter' && placed.status === 'awaiting_payment') placed = await api(`/kiosk/orders/${placed.id}/counter`, send('POST', {}));
      setOrder(placed);
      return placed;
    } catch (e) {
      menu.reload();
      throw e;
    }
  }

  /** The number on the receipt printer, or for a paid self-checkout its receipt, when set up. */
  async function printTicket(placed, done) {
    if (s.print === false || !checkout.data?.receipt_printer) return;
    const path = scan && done ? `/terminal-payments/${done.id}/print` : `/kiosk/orders/${placed.id}/print`;
    try { await api(path, send('POST', {})); setPrinting(scan && done ? 'Your receipt is printing.' : 'Your number is printing.'); }
    catch (e) { setPrinting(`Nothing could be printed: ${e.message}`); }
  }

  function finish(placed, done = null) {
    setStep('done');
    setAsking(null);
    lastTouch.current = Date.now();
    printTicket(placed, done);
  }

  const payAtCounter = () => act(async () => {
    setMessage('');
    finish(await place('counter'));
  });

  const payWith = chosen => act(async () => {
    setMessage('');
    const placed = await place('now');
    const body = chosen.kind === 'reader' ? {reader: reader.id} : {method: chosen.id, receipt_base: shareBase()};
    setPayment(await api('/terminal-payments', send('POST', {...body, order_id: placed.id})));
    setStep('paying');
  });

  function update(next) {
    if (next.status === 'paid') {
      setPayment(next);
      const placed = {...order, status: 'paid', payment_status: 'paid'};
      setOrder(placed);
      finish(placed, next);
    } else if (next.status === 'pending') setPayment(next);
    else {
      setMessage(next.message === 'Cancelled.' ? 'Payment cancelled. Please choose again.' : next.message || 'The payment did not go through. Please choose again.');
      setPayment(null);
      setStep('pay');
    }
  }

  usePolling(async () => {
    if (step !== 'paying' || !payment) return;
    try { update(await api(`/terminal-payments/${payment.id}`)); } catch { /* checked again shortly */ }
  }, 2000, [step, payment?.id]);

  const cancelPayment = () => act(async () => update(await api(`/terminal-payments/${payment.id}/cancel`, send('POST', {}))));
  const simulate = () => act(async () => update(await api(`/terminal-payments/${payment.id}/simulate`, send('POST', {}))));
  const confirmStaff = () => act(async () => {
    const password = await ask('Staff: enter your password to confirm the money arrived in your bank account.', {action: 'Confirm', input: {type: 'password', label: 'Password'}});
    if (password) update(await api(`/terminal-payments/${payment.id}/cash`, send('POST', {password})));
  });
  const printReceipt = () => act(async () => {
    await api(`/terminal-payments/${payment.id}/print`, send('POST', {}));
    setPrinting('Your receipt is printing.');
  });

  /** Back to the dishes to change the order: an order placed for paying here is dropped. */
  const backToOrder = () => act(async () => {
    if (order?.status === 'awaiting_payment') await api(`/kiosk/orders/${order.id}/cancel`, send('POST', {}));
    setOrder(null);
    request.current = requestId();
    setMessage('');
    setStep(scan ? 'scan' : 'menu');
  });

  async function leave() {
    const password = await ask('Staff: enter your password to leave the kiosk.', {action: 'Leave', input: {type: 'password', label: 'Password'}});
    if (!password) return;
    act(async () => {
      await api('/checkout/unlock', send('POST', {password}));
      if (document.fullscreenElement) await document.exitFullscreen?.();
      location.href = `${base}?owner=1`;
    });
  }

  const receiptLink = token => network?.online_address ? `${network.online_address}/?receipt=${token}` : `${shareBase()}${base}?receipt=${token}`;
  const typeCode = event => { event.preventDefault(); scanned.current(typed); setTyped(''); };

  // A manager turned the kiosk off under Add-ons.
  if (me.data && !me.data.addons?.includes('kiosk')) return <div className="checkout-screen"><div className="card settings">
    <h2>The self-order kiosk is turned off</h2>
    <p>A manager can turn it on under More → Add-ons.</p>
    <a className="button-link" href={`${base}?owner=1`}>Back to the dashboard</a>
  </div></div>;

  const languageSwitch = extra.length > 0 && <nav className="language-switch kiosk-languages" aria-label="Menu language">
    {[languages.base, ...extra].map(code => <button key={code} type="button" lang={code} className={code === (lang || languages.base) ? '' : 'secondary'}
      aria-pressed={code === (lang || languages.base)} onClick={() => setLang(code)}>{languages.names[code] || code}</button>)}
  </nav>;

  /** The order so far, its total and the way on. */
  const summary = <aside className="card kiosk-cart" aria-label="Your order">
    <h2>{scan ? 'Your items' : 'Your order'}</h2>
    {!scan && <p className="kiosk-where">{fulfillment === 'eat_in' ? 'Eat here' : 'Take away'}</p>}
    {cart.length ? <ul className="kiosk-lines">
      {countItems(cart).map(({id, count: n}) => {
        const item = find(id);
        const name = item ? t.name(item) : '';
        return <li key={id}>
          <span>{name}<small>{money((item?.price || 0) * n, currency)}</small></span>
          <Stepper value={n} min={0} max={n + 100 - cart.length} label={name} onChange={next => setCountOf(id, next)}/>
        </li>;
      })}
    </ul> : <p>{scan ? 'Scan your first item.' : 'Tap a dish to add it.'}</p>}
    {tax > 0 && <p className="kiosk-tax">{money(subtotal, currency)} + {taxName} {money(tax, currency)}</p>}
    <p className="kiosk-total"><span>Total</span><strong>{money(total, currency)}</strong></p>
    <button type="button" className="kiosk-pay" disabled={!cart.length || busy} onClick={() => { setMessage(''); setStep('pay'); }}>Pay {money(total, currency)}</button>
    <button type="button" className="secondary" onClick={reset}>Start over</button>
  </aside>;

  return <div className={`kiosk-screen${scan ? ' kiosk-scan' : ''}`} lang={lang || undefined} dir={direction(lang)}>
    <ConnectionBar/>
    <div className="kiosk-corner">
      {!document.fullscreenElement && document.documentElement.requestFullscreen &&
        <button type="button" className="secondary" onClick={fill}>Full screen</button>}
      <button type="button" className="secondary" onClick={leave}>Staff</button>
    </div>
    {message && <p role="alert" className="checkout-message">{message}</p>}

    {step === 'start' && <section className="kiosk-welcome">
      <button type="button" className="kiosk-start" onClick={begin}>
        {me.data?.logo_url && <img className="kiosk-logo" src={me.data.logo_url} alt=""/>}
        <strong className="kiosk-name">{me.data?.name}</strong>
        <span className="kiosk-touch">{scan ? 'Touch to start' : 'Touch to order'}</span>
        {scan && <small>or scan your first item</small>}
      </button>
      {languageSwitch}
    </section>}

    {step === 'where' && <section className="checkout-step">
      <h2>Where will you eat?</h2>
      <div className="checkout-tiles kiosk-where-tiles">
        <button type="button" onClick={() => choose('eat_in')}><span>Eat here</span></button>
        <button type="button" onClick={() => choose('takeaway')}><span>Take away</span></button>
      </div>
      <div className="checkout-actions"><button type="button" className="secondary" onClick={reset}>Start over</button></div>
    </section>}

    {step === 'menu' && <section className="kiosk-order">
      <div className="kiosk-browse">
        {languageSwitch}
        {categories.length > 1 && <nav className="kiosk-categories" aria-label="Categories">
          {categories.map(c => <button type="button" key={c} className={c === shown ? '' : 'secondary'} aria-pressed={c === shown} onClick={() => setCategory(c)}>{t.category(c)}</button>)}
        </nav>}
        {!menu.data ? <p role="status">Loading the menu…</p> : !items.length ? <p>The menu is being prepared.</p>
          : <div className="kiosk-dishes">
            {items.filter(item => (item.category?.trim() || 'Other') === shown).map(item => <button type="button" key={item.id}
              className={`kiosk-dish${item.available ? '' : ' sold-out'}`} disabled={!item.available} onClick={() => { setDish(item); setCount(1); }}>
              {item.photo_url ? <img src={item.photo_url} alt="" loading="lazy"/> : <span className="kiosk-dish-blank" aria-hidden="true"/>}
              <strong>{t.name(item)}</strong>
              <span>{item.available ? money(item.price, currency) : 'Sold out'}</span>
            </button>)}
          </div>}
        {addedRate > 0 && <p className="menu-tax-note">Prices are before {taxName}, which is added to your order.</p>}
      </div>
      {summary}
    </section>}

    {step === 'scan' && <section className="kiosk-order">
      <div className="kiosk-browse">
        <h2>Scan your items</h2>
        <p>Hold each barcode under the scanner. To buy more of one, scan it again or tap +.</p>
        {added && find(added) && <p className="kiosk-added" role="status">Added: {t.name(find(added))}</p>}
        <form className="checkout-order" onSubmit={typeCode}>
          <label>Or type the barcode
            <input value={typed} maxLength={64} autoComplete="off" onChange={e => setTyped(e.target.value)}/>
          </label>
          <button disabled={!typed.trim()}>Add</button>
        </form>
        {cameraReads() && <p><button type="button" className="secondary kiosk-camera-button" onClick={() => setCamera(true)}>Scan with camera</button></p>}
      </div>
      {summary}
    </section>}

    {step === 'pay' && <section className="checkout-step">
      <h2>How would you like to pay {money(total, currency)}?</h2>
      <div className="checkout-tiles checkout-methods">
        {byCard && <button type="button" className="method-reader" disabled={busy} onClick={() => payWith({kind: 'reader'})}>
          <span>Card</span><small>Tap or insert your card here</small>
        </button>}
        {codes.map(m => <button type="button" key={m.id} className={`method-${m.kind}`} disabled={busy} onClick={() => payWith(m)}>
          <span>{m.label}</span><small>{m.kind === 'transfer' ? 'With your bank app' : 'Pay on your phone'}</small>
        </button>)}
        {s.counter !== false && <button type="button" className="method-cash" disabled={busy} onClick={payAtCounter}>
          <span>Pay at the counter</span><small>{scan ? 'Cash or card at the counter' : 'Cash or card when you collect'}</small>
        </button>}
      </div>
      {!byCard && !codes.length && s.counter === false && <p>Paying here is not set up yet. Please ask a member of staff.</p>}
      <div className="checkout-actions"><button type="button" className="secondary" disabled={busy} onClick={backToOrder}>Back</button></div>
    </section>}

    {step === 'paying' && payment && <section className="checkout-step checkout-paying">
      <h2>{payment.method === 'card' ? 'Card' : method?.label || 'Paying'} · {money(payment.amount, payment.currency)}</h2>
      {payment.qr && <Code value={payment.qr} label={`${method?.label} code`}/>}
      <p className="checkout-hint">{payment.method === 'card' ? `Tap, insert or swipe your card, phone or watch on ${reader?.label || 'the card reader'}.` : method?.hint}</p>
      <p role="status">Waiting for the payment…</p>
      <div className="checkout-actions">
        {staffConfirmed(payment.method) && <button type="button" disabled={busy} onClick={confirmStaff}>Staff: payment received</button>}
        {payment.method === 'card' && reader?.simulated && reader?.test_mode && reader?.provider === 'stripe' &&
          <button type="button" disabled={busy} onClick={simulate}>Simulate card tap</button>}
        <button type="button" className="secondary" disabled={busy} onClick={cancelPayment}>Cancel</button>
      </div>
    </section>}

    {step === 'done' && order && <section className="checkout-step kiosk-done">
      <h2 className="kiosk-number-heading">Your number is <strong className="kiosk-number">{order.number ?? order.id}</strong></h2>
      <p className="kiosk-done-title">{paid ? 'Paid. Thank you!' : 'Please pay at the counter.'}</p>
      <p>{scan ? (paid ? 'Take your things and your receipt. Have a nice day!' : 'Show this number at the counter to pay.')
        : paid ? 'We will call your number when your order is ready.' : 'Show this number at the counter. We are already starting on your order.'}</p>
      {printing && <p role="status">{printing}</p>}
      <div className="checkout-receipt-actions kiosk-receipt">
        {paid && payment.receipt_token && <figure>
          <Code value={receiptLink(payment.receipt_token)} label="Receipt on your phone"/>
          <figcaption>Scan for the receipt on your phone</figcaption>
        </figure>}
        {paid && checkout.data?.receipt_printer && !(scan && s.print !== false) &&
          <button type="button" className="secondary" disabled={busy} onClick={printReceipt}>Print a receipt</button>}
        <button type="button" onClick={reset}>Done</button>
      </div>
    </section>}

    {dish && <div className="modal-backdrop" onClick={event => { if (event.target === event.currentTarget) setDish(null); }}>
      <div role="dialog" aria-modal="true" aria-labelledby="kiosk-dish-title" className="kiosk-panel">
        {dish.photo_url && <img className="kiosk-dish-photo" src={dish.photo_url} alt=""/>}
        <h2 id="kiosk-dish-title">{t.name(dish)}</h2>
        {t.description(dish) && <p>{t.description(dish)}</p>}
        {t.allergens(dish) && <p className="allergens">Allergens: {t.allergens(dish)}</p>}
        <p className="split-people">How many? <Stepper value={count} min={1} max={Math.max(1, 100 - cart.length)} label={t.name(dish)} onChange={setCount}/></p>
        <div className="checkout-actions">
          <button type="button" className="secondary" onClick={() => setDish(null)}>Back</button>
          <button type="button" disabled={cart.length >= 100} onClick={() => { add(dish.id, count); setDish(null); }}>Add to order · {money(dish.price * count, currency)}</button>
        </div>
      </div>
    </div>}

    {camera && <Camera onClose={() => setCamera(false)} onCode={code => { setCamera(false); scanned.current(code); }}/>}

    {asking !== null && <div className="modal-backdrop" onClick={() => { setAsking(null); lastTouch.current = Date.now(); }}>
      <div role="alertdialog" aria-modal="true" aria-labelledby="kiosk-ask-title" className="kiosk-panel kiosk-ask">
        <h2 id="kiosk-ask-title">Are you still there?</h2>
        <p>Starting over in {asking} s.</p>
        <button type="button">I am still here</button>
      </div>
    </div>}
  </div>;
}
