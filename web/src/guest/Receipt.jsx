import React, {useState} from 'react';
import {api} from '../lib/api';
import {money} from '../lib/format';
import {usePolling} from '../lib/hooks';

/** Prints only the receipt on the page, on narrow receipt paper or a normal page. */
export function printReceipt() {
  const done = () => { document.body.classList.remove('printing-receipt'); window.removeEventListener('afterprint', done); };
  document.body.classList.add('printing-receipt');
  window.addEventListener('afterprint', done);
  window.print();
}

/** A paid bill: the restaurant, what was paid for and how. */
export function ReceiptView({receipt}) {
  const {restaurant} = receipt;
  return <article className="receipt" aria-label="Receipt">
    <div className="receipt-head">
      <h2>{restaurant.name}</h2>
      {restaurant.address && <p>{restaurant.address}</p>}
      {restaurant.phone && <p>{restaurant.phone}</p>}
      <p>Receipt {receipt.number}{receipt.table_number != null ? ` · Table ${receipt.table_number}` : ''}{receipt.order_id != null ? ` · Order #${receipt.order_id}` : ''}</p>
      {receipt.local_time && <p>{receipt.local_time}</p>}
    </div>
    <table>
      <tbody>
        {receipt.lines.map(line => <tr key={`${line.name}-${line.price}`}>
          <td>{line.count} × {line.name}</td><td>{money(line.count * line.price, receipt.currency)}</td>
        </tr>)}
      </tbody>
      <tfoot>
        {receipt.split === 'equal' ? <>
          <tr><td>Bill total</td><td>{money(receipt.bill_total, receipt.currency)}</td></tr>
          <tr><th>Your share</th><th>{money(receipt.amount, receipt.currency)}</th></tr>
        </> : <tr><th>Total</th><th>{money(receipt.amount, receipt.currency)}</th></tr>}
        <tr><td>Paid by</td><td>{receipt.method}</td></tr>
      </tfoot>
    </table>
    <p className="receipt-thanks">Thank you!</p>
  </article>;
}

/** The guest's receipt page (/?receipt=<token>), opened by QR from the checkout screen or after paying on the phone. */
export default function ReceiptPage({token}) {
  const [receipt, setReceipt] = useState(null);
  const [error, setError] = useState('');
  const pending = !receipt || receipt.status === 'pending';
  usePolling(async () => {
    if (!pending) return;
    try { setReceipt(await api(`/receipts/${encodeURIComponent(token)}`)); setError(''); }
    catch (e) { setError(e.message); }
  }, 3000, [pending]);

  return <section className="receipt-page">
    {error && !receipt && <p role="alert">{error}</p>}
    {!receipt && !error && <p role="status">Loading your receipt…</p>}
    {receipt?.status === 'pending' && <p role="status" className="receipt-waiting">Waiting for your payment to go through…</p>}
    {receipt && ['failed', 'cancelled'].includes(receipt.status) && <p role="alert">This payment did not go through. Please choose another way to pay at the checkout.</p>}
    {receipt?.status === 'paid' && <>
      <ReceiptView receipt={receipt}/>
      <div className="guest-actions">
        <button type="button" onClick={printReceipt}>Print or save</button>
        {receipt.restaurant.review_url && <a className="button-link secondary-link" href={receipt.restaurant.review_url} target="_blank" rel="noreferrer">Review us on Google</a>}
      </div>
    </>}
  </section>;
}
