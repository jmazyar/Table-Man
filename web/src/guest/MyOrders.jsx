import React, {useRef, useState} from 'react';
import {api, send} from '../lib/api';
import {money, orderStatusLabel, summarizeItems, time} from '../lib/format';
import {usePolling} from '../lib/hooks';

const steps = ['new', 'accepted', 'preparing', 'ready', 'completed'];

/** The page to come back to after paying online: this one, as the guest sees it. */
export function returnUrl() {
  return window.location.origin + window.location.pathname + window.location.search;
}

/** Live status of the orders this browser placed in the last 12 hours. */
export default function MyOrders({slug, stored, setStored, reviewUrl}) {
  const [orders, setOrders] = useState({});
  const [offline, setOffline] = useState(false);
  const [payError, setPayError] = useState('');
  const paying = useRef(false);
  const recent = stored.filter(entry => Date.now() - entry.at < 12 * 3600 * 1000).slice(-5);
  usePolling(async () => {
    // null: the restaurant says the order does not exist. undefined: no answer (for example a Wi-Fi
    // drop), so the order is kept and checked again on the next round.
    // Completed and cancelled orders no longer change: they are not asked for again.
    const open = recent.filter(entry => !['completed', 'cancelled'].includes(orders[entry.token]?.status));
    const results = await Promise.all(open.map(entry =>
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
  }, 10000, [recent.map(e => e.token).join(), Object.values(orders).map(o => o?.status).join()]);
  async function pay(token) {
    if (paying.current) return;
    paying.current = true;
    setPayError('');
    try {
      const result = await api(`/public/${encodeURIComponent(slug)}/orders/${encodeURIComponent(token)}/pay`, send('POST', {return_url: returnUrl()}));
      window.location.assign(result.payment_url);
    } catch (e) { setPayError(e.message); paying.current = false; }
  }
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
        {order.status === 'awaiting_payment'
          ? <div className="pay-now">
            <p>This order goes to the kitchen once it is paid.</p>
            <button className="primary" onClick={() => pay(entry.token)}>Pay now</button>
            {payError && <p role="alert">{payError}</p>}
          </div>
          : order.status === 'cancelled'
          ? <p>{order.payment_status === 'paid'
            ? 'This order was cancelled, but your payment went through. Please show this message to a member of staff, who will refund you.'
            : order.payment_method === 'online'
            ? 'This order was not paid in time, so it was cancelled. You can order again.'
            : 'The restaurant could not accept this order. Please ask a member of staff.'}</p>
          : <ol className="progress">{steps.slice(0, 4).map((s, i) => <li key={s} className={i <= step ? 'done' : ''}>{orderStatusLabel[s]}</li>)}</ol>}
        <p>{summarizeItems(order.items).map(i => `${i.count} × ${i.name}`).join(', ')} · {money(order.total, order.currency)}{order.payment_status === 'paid' ? (order.payment_method === 'online' ? ' · Paid online' : ' · Paid') : ''}</p>
        {reviewUrl && order.payment_status === 'paid' && order.status !== 'cancelled' && <p className="review-prompt">
          Thank you! Enjoyed it? <a className="button-link review-link" href={reviewUrl} target="_blank" rel="noopener noreferrer">Review us on Google</a>
        </p>}
      </div>;
    })}
  </section>;
}
