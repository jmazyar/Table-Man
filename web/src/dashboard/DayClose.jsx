import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {dateTime, localDateInput, money} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

/** Prints only the day report on the page. */
function printReport() {
  const done = () => { document.body.classList.remove('printing-day'); window.removeEventListener('afterprint', done); };
  document.body.classList.add('printing-day');
  window.addEventListener('afterprint', done);
  window.print();
}

/**
 * The end of the day: what was taken and how, the cash count against what the payments say
 * should be in the till, and a day report to print or keep.
 */
export default function DayClose({restaurant}) {
  const [date, setDate] = useState(() => localDateInput());
  const report = useResource(`/reports/day?date=${date}`);
  const checkout = useResource('/checkout');
  const [counted, setCounted] = useState('');
  const [note, setNote] = useState('');
  const {busy, message, setMessage, run} = useAction();
  const data = report.data;
  const currency = data?.currency || restaurant.currency;
  const countedCents = counted.trim() === '' ? null : Math.round(Number(counted.replace(',', '.')) * 100);
  const difference = countedCents == null || !Number.isFinite(countedCents) || !data ? null : countedCents - data.expected_cash;

  function close(event) {
    event.preventDefault();
    if (countedCents == null || !Number.isFinite(countedCents) || countedCents < 0) { setMessage('Enter the cash you counted.'); return; }
    run(async () => {
      report.setData(await api('/reports/day/close', send('POST', {date, counted_cash: countedCents, note})));
      setCounted(''); setNote('');
    }, 'Day closed. Print the report to keep a copy.');
  }
  const printOnPrinter = () => run(() => api('/reports/day/print', send('POST', {date})), 'The day report is printing.');

  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">CLOSING TIME</p><h2>End of day</h2>
        <p>Takings count on the day they were paid{data ? `, in the restaurant's time zone (${data.timezone})` : ''}.</p></div>
      <label className="inline-date">Day<input type="date" value={date} max={localDateInput()} onChange={e => e.target.value && setDate(e.target.value)}/></label>
    </div>
    {(message || report.error) && <p role="status">{message || report.error}</p>}
    {!data ? <p role="status">Loading the day…</p> : <div className="grid day-close">
      <article className="card day-report" aria-label={`Day report ${data.day}`}>
        <h3>{restaurant.name} · {data.day}</h3>
        <table className="table">
          <thead><tr><th>Taken by</th><th>Payments</th><th>Amount</th></tr></thead>
          <tbody>
            {data.takings.length ? data.takings.map(t => <tr key={t.method}><td>{t.label}</td><td>{t.payments}</td><td>{money(t.amount, currency)}</td></tr>)
              : <tr><td colSpan="3">Nothing was paid on this day.</td></tr>}
          </tbody>
          <tfoot>
            <tr><th>Total taken</th><th/><th>{money(data.takings_total, currency)}</th></tr>
            {data.tips > 0 && <tr><td>Tips included</td><td/><td>{money(data.tips, currency)}</td></tr>}
            {data.tax?.amount > 0 && <tr><td>{data.tax.label} included</td><td/><td>{money(data.tax.amount, currency)}</td></tr>}
          </tfoot>
        </table>
        {data.takings.some(t => t.method === 'unrecorded') && <p className="qr-notice">“Not recorded” are orders marked paid without saying how. Choose cash or card when you mark an order paid.</p>}
        <div className="stats day-stats">
          <div className="stat"><small>Orders</small><strong>{data.orders.count}</strong><small>{money(data.orders.sales, currency)} in sales</small></div>
          <div className="stat"><small>Cancelled</small><strong>{data.orders.cancelled}</strong></div>
          <div className="stat"><small>Still unpaid</small><strong>{data.orders.unpaid_count}</strong><small>{money(data.orders.unpaid_total, currency)}</small></div>
        </div>
        {data.orders.other_currency > 0 && <p>{data.orders.other_currency} orders in another currency are not counted here.</p>}
        <h4>Cash</h4>
        <table className="table">
          <tbody>
            <tr><td>Cash expected in the till</td><td>{money(data.expected_cash, currency)}</td></tr>
            {data.close && <>
              <tr><td>Cash counted</td><td>{money(data.close.counted_cash, currency)}</td></tr>
              <tr className={data.close.difference ? 'cash-off' : undefined}><td>Difference</td><td>{data.close.difference > 0 ? '+' : ''}{money(data.close.difference, currency)}</td></tr>
            </>}
          </tbody>
        </table>
        {data.close ? <p>Closed by {data.close.closed_by}, {dateTime(data.close.closed_at)}.{data.close.note ? ` Note: ${data.close.note}` : ''}</p>
          : <p>This day is not closed yet.</p>}
        {data.top_items.length > 0 && <>
          <h4>Sold most</h4>
          <ol className="day-top">{data.top_items.map(item => <li key={item.name}>{item.quantity} × {item.name}</li>)}</ol>
        </>}
      </article>
      <div>
        <form className="card" onSubmit={close}>
          <h3>{data.close ? 'Count the cash again' : 'Close the day'}</h3>
          <p>Count the cash in the till, minus the change you started with, and enter it here.</p>
          <label>Cash counted ({currency})<input inputMode="decimal" value={counted} onChange={e => setCounted(e.target.value)} placeholder="0.00" required/></label>
          {difference != null && <p className={difference ? 'cash-off' : 'cash-ok'} role="status">
            {difference === 0 ? 'The cash matches.' : difference > 0 ? `${money(difference, currency)} more than expected.` : `${money(-difference, currency)} less than expected.`}
          </p>}
          <label>Note <span className="optional">(optional)</span><input maxLength="500" value={note} onChange={e => setNote(e.target.value)} placeholder="e.g. 5.00 paid out for milk"/></label>
          <button disabled={busy}>{data.close ? 'Save the new count' : 'Close the day'}</button>
        </form>
        <div className="card">
          <h3>Print</h3>
          <div className="guest-actions">
            <button type="button" className="secondary" onClick={printReport}>Print or save as PDF</button>
            {checkout.data?.receipt_printer && <button type="button" className="secondary" disabled={busy} onClick={printOnPrinter}>Print on the receipt printer</button>}
          </div>
        </div>
      </div>
    </div>}
  </section>;
}
