import React, {useState} from 'react';
import {api} from '../lib/api';
import {money, orderStatusLabel, summarizeItems, time} from '../lib/format';
import {usePolling} from '../lib/hooks';

const steps = ['new', 'accepted', 'preparing', 'ready', 'completed'];

/** Live status of the orders this browser placed in the last 12 hours. */
export default function MyOrders({slug, stored, setStored}) {
  const [orders, setOrders] = useState({});
  const [offline, setOffline] = useState(false);
  const recent = stored.filter(entry => Date.now() - entry.at < 12 * 3600 * 1000).slice(-5);
  usePolling(async () => {
    // null: the restaurant says the order does not exist. undefined: no answer (for example a Wi-Fi
    // drop), so the order is kept and checked again on the next round.
    const results = await Promise.all(recent.map(entry =>
      api(`/public/${encodeURIComponent(slug)}/orders/${encodeURIComponent(entry.token)}`).then(order => [entry.token, order])
        .catch(error => [entry.token, error.status === 404 ? null : undefined])));
    setOffline(results.some(([, order]) => order === undefined));
    setOrders(previous => {
      const next = {...previous};
      results.forEach(([token, order]) => { if (order !== undefined) next[token] = order; });
      return next;
    });
    const missing = results.filter(([, order]) => order === null).map(([token]) => token);
    if (missing.length || recent.length !== stored.length) setStored(previous => previous.filter(e => recent.some(r => r.token === e.token) && !missing.includes(e.token)));
  }, 10000, [recent.map(e => e.token).join()]);
  if (!recent.length) return null;
  return <section className="my-orders" aria-live="polite">
    <p className="eyebrow">YOUR ORDERS</p>
    <h2>Order status</h2>
    {offline && <p role="status">Can't reach the restaurant right now. Your orders are safe; checking again shortly.</p>}
    {recent.slice().reverse().map(entry => {
      const order = orders[entry.token];
      if (!order) return <div className="card" key={entry.token}><p role="status">Checking order…</p></div>;
      const step = steps.indexOf(order.status);
      return <div className="card order-tracker" key={entry.token}>
        <div className="sectionhead"><strong>Order #{order.id} · {time(order.created_at)}</strong><span className="table-pill">{orderStatusLabel[order.status]}</span></div>
        {order.status === 'cancelled'
          ? <p>The restaurant could not accept this order. Please ask a member of staff.</p>
          : <ol className="progress">{steps.slice(0, 4).map((s, i) => <li key={s} className={i <= step ? 'done' : ''}>{orderStatusLabel[s]}</li>)}</ol>}
        <p>{summarizeItems(order.items).map(i => `${i.count} × ${i.name}`).join(', ')} · {money(order.total, order.currency)}{order.payment_status === 'paid' ? ' · Paid' : ''}</p>
      </div>;
    })}
  </section>;
}
