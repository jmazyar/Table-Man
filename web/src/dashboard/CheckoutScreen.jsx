import React, {useEffect, useRef, useState} from 'react';
import QRCode from 'qrcode';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {base, isLocalAddress, money, setShareOrigin, shareBase} from '../lib/format';
import {usePolling, useResource} from '../lib/hooks';
import {printReceipt, ReceiptView} from '../guest/Receipt';

const READER = 'tableman_reader';
/** Back to the start after this long without a touch, unless a payment is running. */
const IDLE_MS = 120 * 1000;

/** A QR code drawn in the page. */
function Code({value, label}) {
  const [image, setImage] = useState('');
  useEffect(() => {
    let live = true;
    QRCode.toDataURL(value, {width: 560, margin: 2, errorCorrectionLevel: 'M'}).then(url => { if (live) setImage(url); });
    return () => { live = false; };
  }, [value]);
  return image ? <img className="checkout-code" src={image} alt={label}/> : <div className="checkout-code"/>;
}

/**
 * The checkout screen (/?checkout=1) for a touch screen at the counter, facing guests: find the
 * table or order, review the bill, choose how to pay, pay, and print or scan the receipt. Staff
 * leave it with their password.
 */
export default function CheckoutScreen() {
  const settings = useResource('/checkout');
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
  const lastTouch = useRef(Date.now());

  useEffect(() => {
    api('/network').then(net => {
      if (isLocalAddress() && net.address) setShareOrigin(new URL(net.address).origin);
      setNetwork(net);
    }).catch(() => setNetwork({}));
    const touched = () => { lastTouch.current = Date.now(); };
    window.addEventListener('pointerdown', touched);
    return () => window.removeEventListener('pointerdown', touched);
  }, []);

  const reset = () => { setStep('start'); setTarget(null); setBill(null); setPayment(null); setReceipt(null); setMessage(''); setOrderNumber(''); };

  // An unattended screen goes back to the start; a finished one sooner.
  usePolling(() => {
    const idle = Date.now() - lastTouch.current;
    if ((step === 'review' || step === 'methods') && idle > IDLE_MS) reset();
    if (step === 'done' && idle > IDLE_MS / 2) reset();
  }, 5000, [step]);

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
    setStep('review');
  });

  const readerList = readers.data?.readers || [];
  const reader = readerList.find(r => r.id === localStorage.getItem(READER)) || readerList[0];
  const methods = (settings.data?.methods || []).filter(m => !m.hidden && (m.kind !== 'reader' || reader));
  const method = payment ? (methods.find(m => m.id === payment.method) || (settings.data?.methods || []).find(m => m.id === payment.method)) : null;

  const pay = chosen => act(async () => {
    setMessage('');
    const body = chosen.kind === 'reader' ? {reader: reader.id} : {method: chosen.id, receipt_base: shareBase()};
    const started = await api('/terminal-payments', send('POST', {...body, ...target}));
    setPayment(started);
    setStep('paying');
  });

  async function finished(paid) {
    setPayment(paid);
    try { setReceipt(await api(`/receipts/${encodeURIComponent(paid.receipt_token)}`)); } catch { setReceipt(null); }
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
    const password = await ask('Staff: enter your password to confirm the cash was received.', {action: 'Confirm', input: {type: 'password', label: 'Password'}});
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

  return <div className="checkout-screen">
    <div className="checkout-bar">
      <strong>Pay here</strong>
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
        <tbody>{bill.lines.map(line => <tr key={`${line.name}-${line.price}`}>
          <td>{line.count} × {line.name}</td><td>{money(line.count * line.price, bill.currency)}</td>
        </tr>)}</tbody>
        <tfoot><tr><th>Total</th><th>{money(bill.total, bill.currency)}</th></tr></tfoot>
      </table>
      <div className="checkout-actions">
        <button type="button" className="secondary" onClick={reset}>Back</button>
        <button type="button" onClick={() => setStep('methods')}>Choose how to pay</button>
      </div>
    </section>}

    {step === 'methods' && bill && <section className="checkout-step">
      <h2>How would you like to pay {money(bill.total, bill.currency)}?</h2>
      {methods.length ? <div className="checkout-tiles checkout-methods">
        {methods.map(m => <button type="button" key={m.id} className={`method-${m.kind}`} disabled={busy} onClick={() => pay(m)}>
          <span>{m.label}</span>
          <small>{({reader: 'Card reader', scan: 'Scan with the app', phone: 'Pay on your phone', cash: 'At the counter'})[m.kind]}</small>
        </button>)}
      </div> : <p>No payment methods are set up. Staff set them up under More → Payments.</p>}
      <div className="checkout-actions"><button type="button" className="secondary" onClick={() => setStep('review')}>Back</button></div>
    </section>}

    {step === 'paying' && payment && <section className="checkout-step checkout-paying">
      <h2>{method?.label || 'Paying'} · {money(payment.amount, payment.currency)}</h2>
      {payment.qr && <Code value={payment.qr} label={`${method?.label} code`}/>}
      <p className="checkout-hint">{payment.method === 'card' ? `Tap, insert or swipe your card, phone or watch on ${reader?.label || 'the card reader'}.` : method?.hint}</p>
      <p role="status">Waiting for the payment…</p>
      <div className="checkout-actions">
        {payment.method === 'cash' && <button type="button" disabled={busy} onClick={confirmCash}>Staff: cash received</button>}
        {payment.method === 'card' && reader?.simulated && reader?.test_mode && reader?.provider === 'stripe' &&
          <button type="button" disabled={busy} onClick={simulate}>Simulate card tap</button>}
        <button type="button" className="secondary" disabled={busy} onClick={cancel}>Cancel</button>
      </div>
    </section>}

    {step === 'done' && payment && <section className="checkout-step checkout-done">
      <h2>Paid. Thank you!</h2>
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
