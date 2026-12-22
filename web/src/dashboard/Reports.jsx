import React, {useState} from 'react';
import {download} from '../lib/api';
import {localDateInput, money} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

const fulfillmentNames = {table: 'Table', eat_in: 'Eat in', takeaway: 'Takeaway', delivery: 'Delivery'};

/** Sales report for a date range: revenue, daily chart, top dishes, order mix and reservations. */
export default function Reports({restaurant}) {
  const today = new Date();
  const [range, setRange] = useState({from: localDateInput(new Date(today.getTime() - 29 * 864e5)), to: localDateInput(today)});
  const report = useResource(`/reports?from=${range.from}&to=${range.to}`);
  const {busy, message, run} = useAction();
  const [day, setDay] = useState(null);
  const data = report.data;
  const currency = restaurant.currency;
  const daily = data ? data.daily.filter(d => d.currency === currency) : [];
  const max = Math.max(1, ...daily.map(d => d.total));
  const setPreset = days => setRange({from: localDateInput(new Date(Date.now() - (days - 1) * 864e5)), to: localDateInput()});

  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">PERFORMANCE</p><h2>Reports</h2><p>Revenue counts completed orders. Dates use the restaurant time zone{data ? ` (${data.timezone})` : ''}.</p></div>
      <button className="secondary" disabled={busy} onClick={() => run(() => download(`/reports/orders.csv?from=${range.from}&to=${range.to}`, `orders-${range.from}-to-${range.to}.csv`))}>Export orders (CSV)</button>
    </div>
    <div className="card report-range">
      <label>From<input type="date" value={range.from} max={range.to} onChange={e => setRange({...range, from: e.target.value})}/></label>
      <label>To<input type="date" value={range.to} min={range.from} onChange={e => setRange({...range, to: e.target.value})}/></label>
      <div className="segmented">{[[1, 'Today'], [7, '7 days'], [30, '30 days'], [90, '90 days']].map(([days, label]) => <button key={days} className="secondary" onClick={() => setPreset(days)}>{label}</button>)}</div>
    </div>
    {(message || report.error) && <p role="alert">{message || report.error}</p>}
    {!data ? <p role="status">Loading report…</p> : <>
      <div className="stats">
        {data.totals.length ? data.totals.map(t => <React.Fragment key={t.currency}>
          <div className="card stat"><small>Revenue ({t.currency})</small><strong>{money(t.total, t.currency)}</strong><small>{money(t.paid_total, t.currency)} recorded as paid</small></div>
          <div className="card stat"><small>Completed orders</small><strong>{t.order_count}</strong><small>Average {money(t.average, t.currency)}</small></div>
        </React.Fragment>) : <div className="card stat"><small>Revenue</small><strong>{money(0, currency)}</strong><small>No completed orders in this range</small></div>}
        <div className="card stat"><small>Reservations</small><strong>{data.reservations.count}</strong><small>{data.reservations.guests} guests · {data.reservations.no_shows} no-shows</small></div>
        <div className="card stat"><small>Table requests</small><strong>{data.service_requests}</strong><small>Assistance, water and bill</small></div>
      </div>
      <div className="card">
        <h3>Daily revenue ({currency})</h3>
        {daily.length ? <>
          {/* A tap (or a hover) on a day shows its figures: touch screens have no tooltips. */}
          <div className="bars" aria-label="Daily revenue chart">
            {daily.map(d => <button type="button" className={`bar${day?.day === d.day ? ' chosen' : ''}`} key={d.day} title={`${d.day}: ${money(d.total, currency)} from ${d.order_count} orders`}
              aria-label={`${d.day}: ${money(d.total, currency)} from ${d.order_count} orders`} aria-pressed={day?.day === d.day} onClick={() => setDay(day?.day === d.day ? null : d)}>
              <span style={{height: `${Math.max(2, (d.total / max) * 100)}%`}}/><small>{d.day.slice(5)}</small>
            </button>)}
          </div>
          <p className="hint" role="status">{day ? `${day.day}: ${money(day.total, currency)} from ${day.order_count} ${day.order_count === 1 ? 'order' : 'orders'}` : 'Tap a day to see its figures.'}</p>
        </> : <p>No completed orders in {currency} for this range.</p>}
      </div>
      <div className="grid report-grid">
        <div className="card">
          <h3>Top dishes</h3>
          {data.top_items.length ? <table className="table">
            <thead><tr><th>Dish</th><th>Sold</th><th>Revenue</th></tr></thead>
            <tbody>{data.top_items.map(item => <tr key={item.name + item.currency}><td>{item.name}</td><td>{item.quantity}</td><td>{money(item.revenue, item.currency)}</td></tr>)}</tbody>
          </table> : <p>No dishes sold yet.</p>}
        </div>
        <div className="card">
          <h3>Order types</h3>
          {data.by_fulfillment.length ? data.by_fulfillment.map(f => <div className="order" key={f.fulfillment}><div>{fulfillmentNames[f.fulfillment] || f.fulfillment}</div><strong>{f.order_count}</strong></div>) : <p>No completed orders.</p>}
          <h3 className="spaced">All orders by status</h3>
          {data.by_status.map(s => <div className="order" key={s.status}><div>{s.status}</div><strong>{s.order_count}</strong></div>)}
        </div>
      </div>
    </>}
  </section>;
}
