import React from 'react';
import {api, send} from '../lib/api';
import {base} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

const KIND = {reader: 'on the card reader', scan: 'code scanned with the app', phone: 'code opens a payment page on the phone', cash: 'confirmed by staff'};

/** Sets up the checkout screen: which payment methods it offers, and the receipt printer. */
export default function CheckoutSettings({me}) {
  const {data, error, setData} = useResource('/checkout');
  const action = useAction();
  const methods = data?.methods || [];

  function toggle(id, shown) {
    const hidden = methods.filter(m => m.hidden && m.id !== id).map(m => m.id).concat(shown ? [] : [id]);
    action.run(async () => setData(await api('/checkout', send('PUT', {hidden}))));
  }
  function savePrinter(event) {
    event.preventDefault();
    const {receipt_printer} = Object.fromEntries(new FormData(event.currentTarget));
    action.run(async () => setData(await api('/checkout', send('PUT', {receipt_printer}))),
      receipt_printer.trim() ? 'Receipt printer saved.' : 'Receipt printer removed. Receipts print through the browser.');
  }

  return <section>
    <p className="eyebrow">CHECKOUT SCREEN</p><h2>Checkout screen</h2>
    <p>A touch screen at the counter where guests pay by themselves, like a self-checkout: they find their table or order,
      check the items, choose how to pay, and get a receipt on paper or on their phone.</p>
    <div className="card settings">
      <h3>Start it</h3>
      <ol>
        <li>On a tablet at the counter, sign in to TableMan and open this page.</li>
        <li>Tap <strong>Open the checkout screen</strong>, then <strong>Full screen</strong>. Turn the tablet to face guests.</li>
        <li>To leave it, tap <strong>Staff</strong> and enter your password.</li>
      </ol>
      <a className="button-link" href={`${base}?checkout=1`}>Open the checkout screen</a>
    </div>
    <div className="card settings">
      <h3>Ways to pay</h3>
      <p>These depend on your currency ({me.currency}) and the accounts connected under Payments. Codes from Stripe need the
        method turned on in your Stripe dashboard (Settings → Payment methods); WeChat Pay, Alipay, PayNow and GrabPay are
        available to Stripe accounts in some countries only.</p>
      {error && <p role="alert">{error}</p>}
      {!data && !error && <p role="status">Loading…</p>}
      {methods.map(m => <label key={m.id} className="delivery-toggle">
        <input type="checkbox" checked={!m.hidden} disabled={action.busy} onChange={event => toggle(m.id, event.target.checked)}/>
        {' '}<strong>{m.label}</strong> · {KIND[m.kind]}{m.id.includes(':') ? ` · ${m.id.split(':')[0][0].toUpperCase()}${m.id.split(':')[0].slice(1)}` : ''}
      </label>)}
      {data && methods.every(m => m.kind === 'cash') && <p>Connect Stripe, Mollie, PayPal or SumUp under More → Payments for cards and apps.</p>}
    </div>
    <form className="card settings" onSubmit={savePrinter}>
      <h3>Receipt printer</h3>
      <p>Receipts print through the tablet's print dialog. A network receipt printer (most thermal printers with a network
        port, using ESC/POS) can also print straight from TableMan: enter its address. Letters other than A–Z print best
        through the print dialog.</p>
      <label>Printer address<input name="receipt_printer" defaultValue={data?.receipt_printer || ''} key={data?.receipt_printer || ''}
        placeholder="192.168.1.50 or 192.168.1.50:9100" autoComplete="off"/></label>
      <p role="status">{action.message}</p>
      <button disabled={action.busy}>Save</button>
    </form>
  </section>;
}
