import React, {useEffect, useState} from 'react';
import QRCode from 'qrcode';
import {api, send} from '../lib/api';
import {money} from '../lib/format';
import {useAction} from '../lib/hooks';
import {printReceipt} from '../guest/Receipt';

/** A rate in hundredths of a percent: 19 %, 7.5 %. */
const percent = rate => `${(rate / 100).toLocaleString(undefined, {maximumFractionDigits: 2})} %`;

/**
 * A table's open bill to hand to the guests, on paper from the browser or the receipt printer.
 * With bank details saved (More → Checkout screen), it carries a code the guests scan with their
 * bank app: the account, the amount left and a reference are filled in.
 */
export default function PrintedBill({number, printer, onClose}) {
  const [bill, setBill] = useState(null);
  const [code, setCode] = useState('');
  const {busy, message, setMessage, run} = useAction();

  useEffect(() => {
    let live = true;
    api(`/checkout/bill?table=${number}`).then(data => { if (live) setBill(data); }, e => { if (live) setMessage(e.message); });
    return () => { live = false; };
  }, [number, setMessage]);
  useEffect(() => {
    let live = true;
    if (bill?.bank_code) QRCode.toDataURL(bill.bank_code, {width: 400, margin: 2, errorCorrectionLevel: 'M'}).then(url => { if (live) setCode(url); });
    return () => { live = false; };
  }, [bill]);

  const toPrinter = () => run(() => api(`/checkout/bill/print?table=${number}`, send('POST', {})), 'Sent to the receipt printer.');
  const added = Boolean(bill?.tax?.added);
  const taxName = bill?.tax ? `${bill.tax.label} ${percent(bill.tax.rate)}` : '';
  const currency = bill?.currency;

  return <div className="printed-bill">
    {!bill ? <p role={message ? 'alert' : 'status'}>{message || 'Loading bill…'}</p> : <>
      <article className="receipt" aria-label="Bill">
        <div className="receipt-head">
          <h2>{bill.restaurant}</h2>
          <p>Bill · {bill.title}</p>
          <p>{new Date().toLocaleString([], {dateStyle: 'medium', timeStyle: 'short'})}</p>
        </div>
        <table>
          <tbody>
            {bill.lines.map(line => <tr key={`${line.name}-${line.price}`}>
              <td>{line.count} × {line.name}</td><td>{money(line.count * (added && line.net != null ? line.net : line.price), currency)}</td>
            </tr>)}
          </tbody>
          <tfoot>
            {added && <>
              <tr><td>Subtotal</td><td>{money(bill.bill_total - bill.tax.amount, currency)}</td></tr>
              <tr><td>{taxName}</td><td>{money(bill.tax.amount, currency)}</td></tr>
            </>}
            {bill.paid > 0 && <>
              <tr><td>Bill total</td><td>{money(bill.bill_total, currency)}</td></tr>
              <tr><td>Already paid</td><td>−{money(bill.paid, currency)}</td></tr>
            </>}
            <tr><th>To pay</th><th>{money(bill.total, currency)}</th></tr>
            {bill.tax && !added && <tr className="receipt-tax"><td>incl. {taxName}</td><td>{money(bill.tax.amount, currency)}</td></tr>}
          </tfoot>
        </table>
        {bill.bank_code && <figure className="bill-code">
          <div className={bill.bank_code.startsWith('SPC\n') ? 'swiss-qr' : undefined}>
            {code ? <img src={code} alt="Bank transfer code"/> : <div className="bill-code-space"/>}
            {bill.bank_code.startsWith('SPC\n') && <span className="swiss-cross"/>}
          </div>
          <figcaption>Scan with your bank app to pay {money(bill.total, currency)}.<br/>Reference {bill.bank_reference}</figcaption>
        </figure>}
        <p className="receipt-thanks">Thank you!</p>
      </article>
      <div className="guest-actions">
        <button disabled={busy || (bill.bank_code && !code)} onClick={printReceipt}>Print</button>
        {printer && <button className="secondary" disabled={busy} onClick={toPrinter}>Receipt printer</button>}
        <button className="secondary" onClick={onClose}>Close</button>
      </div>
      {!bill.bank_code && <small>Save your bank details under More → Checkout screen to print a code guests pay with in their bank app.</small>}
      {message && <p role="status">{message}</p>}
    </>}
  </div>;
}
