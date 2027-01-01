import React, {useEffect, useRef, useState} from 'react';
import QRCode from 'qrcode';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {base, isLocalAddress, money, setShareOrigin, shareBase} from '../lib/format';
import {usePolling, useResource} from '../lib/hooks';
import {printReceipt, ReceiptView} from '../guest/Receipt';
import {useStaffBrand} from '../lib/brand';
import ConnectionBar from '../components/ConnectionBar';

const READER = 'tableman_reader';
/** Back to the start after this long without a touch, unless a payment is running. */
const IDLE_MS = 120 * 1000;
const SPLIT_IDLE_MS = 10 * 60 * 1000;

/** One equal share of `total` among `people`, rounded up as the server does. */
const shareOf = (total, people) => Math.ceil(total / people);
/** Tip buttons, in percent of what the guest pays. */
const TIPS = [5, 10, 15];
/** Paid once staff confirm it: cash, or a bank transfer code. */
const staffConfirmed = method => method === 'cash' || method?.startsWith('bank:');

const range = n => Array.from({length: n}, (_, i) => i);

/** The dishes still to pay, one by one, for the table to say who had each. A dish that guests
 * sharing it paid part of (for example before the screen was restarted) keeps how many shared it,
 * how many of them are still to pay and what is still owed: `share`. */
const unitsOf = bill => bill.lines.flatMap(line => {
  const shared = line.shared || [];
  const unit = (key, share) => ({key: `${line.name}|${line.price}|${key}`, name: line.name, price: line.price, share, guests: []});
  return [...range(line.count - line.paid - shared.length).map(n => unit(n)), ...shared.map((share, n) => unit(`s${n}`, share))];
});

/** What one guest pays for: their own dishes, and their part of dishes they shared, as the server takes them. */
function sharesOf(units, guest) {
  const picks = [];
  units.filter(unit => unit.guests.includes(guest)).forEach(unit => {
    const of = unit.share ? unit.share.of : unit.guests.length;
    const same = picks.find(p => p.name === unit.name && p.price === unit.price && p.of === of);
    if (same) same.count += 1;
    else picks.push({name: unit.name, price: unit.price, of, count: 1});
  });
  return picks;
}
/** About what one guest pays: a shared dish divided, rounded up, or what is left of it divided
 * among those still to pay (the server makes the parts add up exactly). */
const guestPays = (units, guest) => units.filter(unit => unit.guests.includes(guest))
  .reduce((sum, unit) => sum + (unit.share ? Math.ceil(unit.share.owed / unit.share.left) : Math.ceil(unit.price / unit.guests.length)), 0);

/** What `count` of a bill line cost when paid as items: whole dishes first, then what is left of
 * shared ones, as the server takes them. */
function lineCost(line, count) {
  const shared = line.shared || [];
  const whole = line.count - line.paid - shared.length;
  return Math.min(count, whole) * line.price + shared.slice(0, Math.max(0, count - whole)).reduce((sum, share) => sum + share.owed, 0);
}

/** A − n + stepper for touch screens. */
export function Stepper({value, min, max, onChange, label}) {
  return <span className="stepper">
    <button type="button" className="secondary" aria-label={`Fewer ${label}`} disabled={value <= min} onClick={() => onChange(value - 1)}>−</button>
    <strong aria-live="polite">{value}</strong>
    <button type="button" className="secondary" aria-label={`More ${label}`} disabled={value >= max} onClick={() => onChange(value + 1)}>+</button>
  </span>;
}

/** A QR code drawn in the page. */
export function Code({value, label}) {
  const [image, setImage] = useState('');
  useEffect(() => {
    let live = true;
    QRCode.toDataURL(value, {width: 560, margin: 2, errorCorrectionLevel: 'M'}).then(url => { if (live) setImage(url); });
    return () => { live = false; };
  }, [value]);
  const code = image ? <img className="checkout-code" src={image} alt={label}/> : <div className="checkout-code"/>;
  // A Swiss QR-bill code carries the Swiss cross in its middle.
  return value.startsWith('SPC\n') ? <div className="swiss-qr">{code}<span className="swiss-cross"/></div> : code;
}

/**
 * The checkout screen (/?checkout=1) for a touch screen at the counter, facing guests: find the
 * table or order, review the bill, choose how to pay, pay, and print or scan the receipt. Guests
 * can split the bill: each pays an equal share or their own items, or they say who had what (shared
 * dishes divided between those who shared them) and each pays their part, one after the other. Staff
 * leave it with their password.
 */
export default function CheckoutScreen() {
  const settings = useResource('/checkout');
  const me = useResource('/me');
  const readers = useResource('/terminals');
  const tables = useResource('/tables', {poll: 8000});
  const [network, setNetwork] = useState(null);
  const [step, setStep] = useState('start');
  const [target, setTarget] = useState(null);
  const [bill, setBill] = useState(null);
  const [payment, setPayment] = useState(null);
  const [receipt, setReceipt] = useState(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [orderNumber, setOrderNumber] = useState('');
  // A split bill: {people} for an equal share, {items: {"name|price": count}}, or {shares, guest}
  // for one guest's part when the table said who had what.
  const [split, setSplit] = useState(null);
  // Who had what: {guests, units: [{key, name, price, guests: [index]}], paid: [index]}.
  const [plan, setPlan] = useState(null);
  const [people, setPeople] = useState(2);
  const [picked, setPicked] = useState({});
  const [left, setLeft] = useState(0);
  const [tip, setTip] = useState(0);
  const lastTouch = useRef(Date.now());
  useStaffBrand(me.data, true);

  useEffect(() => {
    api('/network').then(net => {
      if (isLocalAddress() && net.address) setShareOrigin(new URL(net.address).origin);
      setNetwork(net);
    }).catch(() => setNetwork({}));
    const touched = () => { lastTouch.current = Date.now(); };
    window.addEventListener('pointerdown', touched);
    return () => window.removeEventListener('pointerdown', touched);
  }, []);

  const reset = () => {
    setStep('start'); setTarget(null); setBill(null); setPayment(null); setReceipt(null); setMessage(''); setOrderNumber('');
    setSplit(null); setPeople(2); setPicked({}); setLeft(0); setTip(0); setPlan(null);
  };

  // An unattended screen goes back to the start; a finished one sooner. While a split bill is
  // partly paid, the next guest may take a while: the screen keeps who had what for 10 minutes.
  const splitting = left > 0 || Boolean(plan?.paid.length);
  usePolling(() => {
    const idle = Date.now() - lastTouch.current;
    if (splitting && idle < SPLIT_IDLE_MS) return;
    if (['review', 'split', 'assign', 'guests', 'tip', 'methods'].includes(step) && idle > IDLE_MS) reset();
    if (step === 'done' && idle > IDLE_MS / 2) reset();
  }, 5000, [step, splitting]);

  async function act(action) {
    setBusy(true);
    try { await action(); } catch (e) { setMessage(e.message); } finally { setBusy(false); }
  }

  const open = next => act(async () => {
    setMessage('');
    const query = next.table_number != null ? `table=${next.table_number}` : `order=${next.order_id}`;
    const found = await api(`/checkout/bill?${query}`);
    if (!found.lines.length) throw new Error(next.order_id != null ? `Order #${next.order_id} has nothing left to pay.` : 'This table has nothing left to pay.');
    setTarget(next);
    setBill(found);
    setSplit(null);
    setPicked({});
    setStep('review');
  });

  const lineKey = line => `${line.name}|${line.price}`;
  const pickedTotal = bill ? bill.lines.reduce((sum, line) => sum + lineCost(line, picked[lineKey(line)] || 0), 0) : 0;
  const due = !bill ? 0 : split?.people ? shareOf(bill.total, split.people) : split?.items ? pickedTotal : split?.shares ? split.amount : bill.total;
  const tips = !!settings.data?.tips_enabled;
  // After choosing what to pay: a tip, if the restaurant offers tips, then how to pay.
  const toPaying = () => { setTip(0); setStep(tips ? 'tip' : 'methods'); };
  const chooseShare = () => { setSplit({people}); toPaying(); };
  const chooseItems = () => { setSplit({items: picked}); toPaying(); };
  const payGuest = guest => { setSplit({shares: sharesOf(plan.units, guest), guest, amount: guestPays(plan.units, guest)}); toPaying(); };
  const setGuests = guests => setPlan(p => ({...p, guests, units: p.units.map(unit => ({...unit, guests: unit.guests.filter(g => g < guests)}))}));
  const assign = (key, guests) => setPlan(p => ({...p, units: p.units.map(unit => unit.key === key ? {...unit, guests} : unit)}));
  const toggleGuest = (unit, guest) => assign(unit.key, unit.guests.includes(guest) ? unit.guests.filter(g => g !== guest) : [...unit.guests, guest].sort((a, b) => a - b));
  // A dish partly paid by guests sharing it takes no more guests than are still to pay.
  const full = unit => unit.share && unit.guests.length >= unit.share.left;
  const unassigned = plan ? plan.units.filter(unit => !unit.guests.length).length : 0;
  // Where "Back" goes from the tip and payment steps.
  const backFromPaying = () => setStep(split?.shares ? 'guests' : split ? 'split' : 'review');

  const readerList = readers.data?.readers || [];
  const reader = readerList.find(r => r.id === localStorage.getItem(READER)) || readerList[0];
  const methods = (settings.data?.methods || []).filter(m => !m.hidden && (m.kind !== 'reader' || reader));
  const method = payment ? (methods.find(m => m.id === payment.method) || (settings.data?.methods || []).find(m => m.id === payment.method)) : null;

  const pay = chosen => act(async () => {
    setMessage('');
    const body = chosen.kind === 'reader' ? {reader: reader.id} : {method: chosen.id, receipt_base: shareBase()};
    if (tip > 0) body.tip = tip;
    if (split?.people) body.people = split.people;
    if (split?.items) body.items = bill.lines.filter(line => split.items[lineKey(line)] > 0)
      .map(line => ({name: line.name, price: line.price, count: split.items[lineKey(line)]}));
    if (split?.shares) body.shares = split.shares;
    const started = await api('/terminal-payments', send('POST', {...body, ...target}));
    setPayment(started);
    setStep('paying');
  });

  async function finished(paid) {
    setPayment(paid);
    try { setReceipt(await api(`/receipts/${encodeURIComponent(paid.receipt_token)}`)); } catch { setReceipt(null); }
    // What the next guest of a split bill still has to pay.
    let rest = 0;
    if (split) {
      const query = target.table_number != null ? `table=${target.table_number}` : `order=${target.order_id}`;
      try { rest = (await api(`/checkout/bill?${query}`)).total; } catch { rest = 0; }
    }
    setLeft(rest);
    if (split?.people) setPeople(Math.max(2, split.people - 1));
    if (split?.shares) setPlan(p => p && {...p, paid: [...p.paid, split.guest]});
    setStep('done');
    tables.reload();
  }

  function update(next) {
    if (next.status === 'paid') finished(next);
    else if (next.status === 'pending') setPayment(next);
    else {
      setMessage(next.message || 'The payment did not go through. Please choose again.');
      setPayment(null);
      setStep('methods');
    }
  }

  usePolling(async () => {
    if (step !== 'paying' || !payment) return;
    try { update(await api(`/terminal-payments/${payment.id}`)); } catch { /* checked again shortly */ }
  }, 2000, [step, payment?.id]);

  const cancel = () => act(async () => update(await api(`/terminal-payments/${payment.id}/cancel`, send('POST', {}))));
  const simulate = () => act(async () => update(await api(`/terminal-payments/${payment.id}/simulate`, send('POST', {}))));
  const confirmCash = () => act(async () => {
    const what = payment.method === 'cash' ? 'the cash was received' : 'the money arrived in your bank account';
    const password = await ask(`Staff: enter your password to confirm ${what}.`, {action: 'Confirm', input: {type: 'password', label: 'Password'}});
    if (password) update(await api(`/terminal-payments/${payment.id}/cash`, send('POST', {password})));
  });
  const printOnPrinter = () => act(async () => {
    await api(`/terminal-payments/${payment.id}/print`, send('POST', {}));
    setMessage('Your receipt is printing.');
  });

  async function leave() {
    const password = await ask('Staff: enter your password to leave the checkout screen.', {action: 'Leave', input: {type: 'password', label: 'Password'}});
    if (!password) return;
    act(async () => {
      await api('/checkout/unlock', send('POST', {password}));
      if (document.fullscreenElement) await document.exitFullscreen?.();
      location.href = `${base}?owner=1`;
    });
  }

  const receiptLink = token => network?.online_address ? `${network.online_address}/?receipt=${token}` : `${shareBase()}${base}?receipt=${token}`;
  const owing = (tables.data || []).filter(t => t.unpaid_total > 0);
  const currency = settings.data?.currency;

  // A manager turned the checkout screen off under Add-ons.
  if (me.data && !me.data.addons?.includes('checkout')) return <div className="checkout-screen"><div className="card settings">
    <h2>The checkout screen is turned off</h2>
    <p>A manager can turn it on under More → Add-ons.</p>
    <a className="button-link" href={`${base}?owner=1`}>Back to the dashboard</a>
  </div></div>;
  return <div className="checkout-screen">
    <ConnectionBar/>
    <div className="checkout-bar">
      <strong className="checkout-title">{me.data?.logo_url && <img className="brand-logo small" src={me.data.logo_url} alt={me.data.name}/>}Pay here</strong>
      <div>
        {!document.fullscreenElement && document.documentElement.requestFullscreen &&
          <button type="button" className="secondary" onClick={() => document.documentElement.requestFullscreen().catch(() => {})}>Full screen</button>}
        <button type="button" className="secondary" onClick={leave}>Staff</button>
      </div>
    </div>

    {settings.error && <p role="alert">{settings.error}</p>}
    {message && <p role="alert" className="checkout-message">{message}</p>}

    {step === 'start' && <section className="checkout-step">
      <h2>Find your bill</h2>
      {owing.length > 0 ? <div className="checkout-tiles">
        {owing.map(t => <button type="button" key={t.table_number} disabled={busy} onClick={() => open({table_number: t.table_number})}>
          <span>Table {t.table_number}</span><small>{money(t.unpaid_total, currency)}</small>
        </button>)}
      </div> : <p>No table has an open bill right now.</p>}
      <form className="checkout-order" onSubmit={event => { event.preventDefault(); if (orderNumber) open({order_id: Number(orderNumber)}); }}>
        <label>Or enter your order number
          <input inputMode="numeric" pattern="[0-9]*" maxLength={9} value={orderNumber} onChange={e => setOrderNumber(e.target.value.replace(/\D/g, ''))}/>
        </label>
        <button disabled={busy || !orderNumber}>Find</button>
      </form>
    </section>}

    {step === 'review' && bill && <section className="checkout-step">
      <h2>{bill.title}</h2>
      <table className="checkout-lines">
        <tbody>{bill.lines.map(line => <tr key={lineKey(line)} className={line.paid === line.count ? 'paid-line' : undefined}>
          <td>{line.count} × {line.name}{line.paid > 0 && <small> · {line.paid === line.count ? 'paid' : `${line.paid} paid`}</small>}</td>
          <td>{money(line.count * line.price, bill.currency)}</td>
        </tr>)}</tbody>
        <tfoot>
          {bill.paid > 0 && <tr><td>Already paid</td><td>{money(bill.paid, bill.currency)}</td></tr>}
          <tr><th>{bill.paid > 0 ? 'Left to pay' : 'Total'}</th><th>{money(bill.total, bill.currency)}</th></tr>
        </tfoot>
      </table>
      <div className="checkout-actions">
        <button type="button" className="secondary" onClick={reset}>Back</button>
        <button type="button" className="secondary" onClick={() => { setPicked({}); setStep('split'); }}>Split the bill</button>
        <button type="button" onClick={() => { setSplit(null); toPaying(); }}>Pay {money(bill.total, bill.currency)}</button>
      </div>
    </section>}

    {step === 'split' && bill && <section className="checkout-step">
      <h2>Split {money(bill.total, bill.currency)}</h2>
      <div className="checkout-split">
        <div className="card">
          <h3>Equal shares</h3>
          <p>Each of you pays the same. Pay one after the other.</p>
          <p className="split-people">Split between <Stepper value={people} min={2} max={20} label="people" onChange={setPeople}/> people</p>
          <button type="button" onClick={chooseShare}>Pay one share: {money(shareOf(bill.total, people), bill.currency)}</button>
        </div>
        <div className="card">
          <h3>Pay for your items</h3>
          {bill.by_item ? <>
            <p>Choose what you had.</p>
            <table className="checkout-lines split-items"><tbody>
              {bill.lines.filter(line => line.count > line.paid).map(line => <tr key={lineKey(line)}>
                <td>{line.name}<small> · {money(line.price, bill.currency)}{line.shared && ` · ${line.shared.length} partly paid`}</small></td>
                <td><Stepper value={picked[lineKey(line)] || 0} min={0} max={line.count - line.paid} label={line.name}
                  onChange={count => setPicked({...picked, [lineKey(line)]: count})}/></td>
              </tr>)}
            </tbody></table>
            <button type="button" disabled={pickedTotal <= 0} onClick={chooseItems}>Pay {money(pickedTotal, bill.currency)}</button>
          </> : <p>Part of this bill was paid in equal shares, so the rest can only be shared equally or paid in full.</p>}
        </div>
        {bill.by_item && <div className="card">
          <h3>Who had what</h3>
          <p>Say who had each dish; a dish you shared is divided between you. Then each of you pays your own.</p>
          <button type="button" onClick={() => { setPlan({guests: 2, units: unitsOf(bill), paid: []}); setStep('assign'); }}>Say who had what</button>
        </div>}
      </div>
      <div className="checkout-actions"><button type="button" className="secondary" onClick={() => setStep('review')}>Back</button></div>
    </section>}

    {step === 'assign' && bill && plan && <section className="checkout-step">
      <h2>Who had what?</h2>
      <p className="split-people">We are <Stepper value={plan.guests} min={2} max={12} label="guests" onChange={setGuests}/> guests.
        Tap who had each dish; tap several for a dish you shared.</p>
      <table className="checkout-lines split-items"><tbody>
        {plan.units.map(unit => <tr key={unit.key}>
          <td>{unit.name}<small> · {unit.share
            ? `shared by ${unit.share.of}, ${money(unit.share.owed, bill.currency)} left for the ${unit.share.left} still to pay`
            : money(unit.price, bill.currency)}</small></td>
          <td><div className="assign-guests">
            {range(plan.guests).map(g => <button type="button" key={g} className={unit.guests.includes(g) ? 'chosen' : 'secondary'}
              disabled={!unit.guests.includes(g) && full(unit)}
              aria-pressed={unit.guests.includes(g)} aria-label={`Guest ${g + 1} had ${unit.name}`} onClick={() => toggleGuest(unit, g)}>{g + 1}</button>)}
            {!unit.share && <button type="button" className={unit.guests.length === plan.guests ? 'chosen' : 'secondary'} aria-pressed={unit.guests.length === plan.guests}
              aria-label={`Everyone shared ${unit.name}`} onClick={() => assign(unit.key, unit.guests.length === plan.guests ? [] : range(plan.guests))}>All</button>}
          </div></td>
        </tr>)}
      </tbody></table>
      <div className="checkout-actions">
        <button type="button" className="secondary" onClick={() => setStep('split')}>Back</button>
        <button type="button" disabled={unassigned > 0} onClick={() => setStep('guests')}>
          {unassigned > 0 ? `${unassigned} ${unassigned === 1 ? 'dish' : 'dishes'} to go` : 'Show what each of us pays'}</button>
      </div>
    </section>}

    {step === 'guests' && bill && plan && <section className="checkout-step">
      <h2>Each of you pays your own</h2>
      <p>One after the other: tap your name to pay. Dishes you shared are divided between you.</p>
      <div className="checkout-split">
        {range(plan.guests).map(g => {
          const picks = sharesOf(plan.units, g);
          return <div className="card" key={g}>
            <h3>Guest {g + 1}</h3>
            <ul className="guest-shares">{picks.map(p => <li key={`${p.name}|${p.price}|${p.of}`}>
              {p.count} × {p.name}{p.of > 1 && <small> · shared by {p.of}</small>}</li>)}</ul>
            {plan.paid.includes(g) ? <p className="guest-paid">Paid ✓</p>
              : picks.length ? <button type="button" onClick={() => payGuest(g)}>Guest {g + 1}: pay {money(guestPays(plan.units, g), bill.currency)}</button>
                : <p>Nothing to pay.</p>}
          </div>;
        })}
      </div>
      <div className="checkout-actions">
        {!plan.paid.length && <button type="button" className="secondary" onClick={() => setStep('assign')}>Back</button>}
      </div>
    </section>}

    {step === 'tip' && bill && <section className="checkout-step">
      <h2>Would you like to add a tip?</h2>
      <p>To {money(due, bill.currency)}. Thank you, it goes to the team.</p>
      <div className="checkout-tiles checkout-tips">
        {TIPS.map(percent => {
          const amount = Math.round(due * percent / 100);
          return <button type="button" key={percent} onClick={() => { setTip(amount); setStep('methods'); }}>
            <span>{percent} %</span><small>{money(amount, bill.currency)}</small>
          </button>;
        })}
        <button type="button" className="secondary" onClick={() => { setTip(0); setStep('methods'); }}><span>No tip</span></button>
      </div>
      <div className="checkout-actions"><button type="button" className="secondary" onClick={backFromPaying}>Back</button></div>
    </section>}

    {step === 'methods' && bill && <section className="checkout-step">
      <h2>How would you like to pay {money(due + tip, bill.currency)}?</h2>
      {tip > 0 && <p>{money(due, bill.currency)} and a tip of {money(tip, bill.currency)}.</p>}
      {methods.length ? <div className="checkout-tiles checkout-methods">
        {methods.map(m => <button type="button" key={m.id} className={`method-${m.kind}`} disabled={busy} onClick={() => pay(m)}>
          <span>{m.label}</span>
          <small>{({reader: 'Card reader', scan: 'Scan with the app', phone: 'Pay on your phone', cash: 'At the counter', transfer: 'With your bank app'})[m.kind]}</small>
        </button>)}
      </div> : <p>No payment methods are set up. Staff set them up under More → Payments.</p>}
      <div className="checkout-actions"><button type="button" className="secondary" onClick={() => (tips ? setStep('tip') : backFromPaying())}>Back</button></div>
    </section>}

    {step === 'paying' && payment && <section className="checkout-step checkout-paying">
      <h2>{method?.label || 'Paying'} · {money(payment.amount, payment.currency)}</h2>
      {payment.qr && <Code value={payment.qr} label={`${method?.label} code`}/>}
      <p className="checkout-hint">{payment.method === 'card' ? `Tap, insert or swipe your card, phone or watch on ${reader?.label || 'the card reader'}.` : method?.hint}</p>
      <p role="status">Waiting for the payment…</p>
      <div className="checkout-actions">
        {payment.method === 'cash' && <button type="button" disabled={busy} onClick={confirmCash}>Staff: cash received</button>}
        {staffConfirmed(payment.method) && payment.method !== 'cash' && <button type="button" disabled={busy} onClick={confirmCash}>Staff: payment received</button>}
        {payment.method === 'card' && reader?.simulated && reader?.test_mode && reader?.provider === 'stripe' &&
          <button type="button" disabled={busy} onClick={simulate}>Simulate card tap</button>}
        <button type="button" className="secondary" disabled={busy} onClick={cancel}>Cancel</button>
      </div>
    </section>}

    {step === 'done' && payment && <section className="checkout-step checkout-done">
      <h2>Paid. Thank you!</h2>
      {left > 0 && <div className="checkout-next card">
        <p><strong>{money(left, payment.currency)}</strong> is still to pay on this bill.</p>
        <button type="button" disabled={busy} onClick={() => {
          setPayment(null); setReceipt(null); setLeft(0);
          if (split?.shares && plan) { setSplit(null); setStep('guests'); } else open(target);
        }}>Next guest</button>
      </div>}
      <div className="checkout-receipt">
        {receipt && <ReceiptView receipt={receipt}/>}
        <div className="checkout-receipt-actions">
          <button type="button" onClick={printReceipt}>Print receipt</button>
          {settings.data?.receipt_printer && <button type="button" className="secondary" disabled={busy} onClick={printOnPrinter}>Print on the receipt printer</button>}
          {payment.receipt_token && <figure>
            <Code value={receiptLink(payment.receipt_token)} label="Receipt on your phone"/>
            <figcaption>Scan for the receipt on your phone</figcaption>
          </figure>}
          {receipt?.restaurant.review_url && <figure>
            <Code value={receipt.restaurant.review_url} label="Review us on Google"/>
            <figcaption>Enjoyed it? Scan to review us on Google</figcaption>
          </figure>}
          <button type="button" className="secondary" onClick={reset}>Done</button>
        </div>
      </div>
    </section>}
  </div>;
}
