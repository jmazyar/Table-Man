import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {COURIERS, courierStatusLabel, dateTime, fulfillmentLabel, money, orderStatuses, orderStatusLabel, sourceName, summarizeItems} from '../lib/format';
import {ask} from '../components/Ask';
import {useAction, useResource} from '../lib/hooks';
import {useLive} from './live';
import CardReader from '../components/CardReader';
import {useDragDrop} from '../lib/drag';
import {useConnection} from '../lib/connection';

/** The courier of an own delivery order: send one with a tap, see where it is, or call it off. */
function Courier({order, couriers, busy, run, onChange}) {
  const active = order.courier_status && !['delivered', 'cancelled'].includes(order.courier_status);
  const open = !['completed', 'cancelled', 'awaiting_payment'].includes(order.status);
  if (!order.courier_status && (!open || !couriers.length)) return null;
  const sendOne = service => run(async () => { await api(`/orders/${order.id}/courier`, send('POST', {service})); await onChange(); }, 'Courier requested.');
  const callOff = async () => await ask(`Call off the courier for order #${order.id}?`, {action: 'Call off courier', danger: true})
    && run(async () => { await api(`/orders/${order.id}/courier`, {method: 'DELETE'}); await onChange(); }, 'Courier called off.');
  return <div className="courier">
    {order.courier_status && <p><b>{courierStatusLabel[order.courier_status] || order.courier_status}</b>{order.courier_url && <> · <a href={order.courier_url} target="_blank" rel="noreferrer">Track</a></>}</p>}
    {active ? <button type="button" className="text" disabled={busy} onClick={callOff}>Call off courier</button>
      : open && couriers.map(id => <button type="button" key={id} className="secondary" disabled={busy} onClick={() => sendOne(id)}>Send a {COURIERS[id]} courier</button>)}
  </div>;
}

export default function Orders({restaurant}) {
  const [status, setStatus] = useState('');
  const [charging, setCharging] = useState(null);
  const list = useResource(`/orders${status ? `?status=${status}` : ''}`, {poll: 15000});
  const live = useLive();
  const {busy, message, run} = useAction();
  const couriers = Object.keys(COURIERS).filter(id => restaurant?.addons?.includes(id));
  const {online} = useConnection();
  // Each change is confirmed in words; a failed one says which order and why.
  const update = (id, body, path = '', done = `Order #${id} updated.`) => run(async () => {
    try { await api(`/orders/${id}${path}`, send('PUT', body)); }
    catch (e) { throw Error(`Order #${id} could not be changed. ${e.message}`); }
    await Promise.all([list.reload(), live.reload()]);
  }, done);
  const changeStatus = (id, status) => update(id, {status}, '', `Order #${id} set to ${orderStatusLabel[status]}.`);
  const markPaid = o => update(o.id, {payment_status: 'paid', payment_method: o.payment_method === 'online' ? null : o.payment_method || null}, '/payment', `Payment recorded for order #${o.id}.`);
  // An order dragged onto a status at the bottom takes that status; onto "Paid", it is marked paid.
  const {drag, source, zone, ghost} = useDragDrop((id, key) => {
    const order = (list.data || []).find(o => o.id === id);
    if (!order) return;
    if (key === 'paid') markPaid(order);
    else if (key.startsWith('status:')) changeStatus(id, key.slice(7));
  });
  const dragged = drag && (list.data || []).find(o => o.id === drag.id);
  const canDrag = o => o.status !== 'awaiting_payment';

  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">SERVICE</p><h2>Orders</h2><p>The latest 200 orders. Use the reports tab to export older orders.</p></div>
      <div className="inline-controls">
        <label>Show<select value={status} onChange={e => setStatus(e.target.value)}><option value="">All orders</option>{orderStatuses.map(s => <option key={s} value={s}>{orderStatusLabel[s]}</option>)}</select></label>
        <button className="secondary" onClick={list.reload}>Refresh</button>
      </div>
    </div>
    {(message || (online && list.error)) && <p role="alert">{message || list.error}</p>}
    {list.data?.length > 0 && <p className="hint">Drag an order onto a status or onto Paid (on a touch screen, hold it first).</p>}
    <div className="card">
      {!list.data ? <p role="status">Loading orders…</p> : list.data.length ? list.data.map(o => <div className="order" key={o.id}
        {...(canDrag(o) ? source(o.id, `#${o.id} · ${money(o.total, o.currency)}`, `status:${o.status}`) : {})}>
        <div>
          <strong>{fulfillmentLabel(o)} · Order #{o.id}{o.daily_number != null && ` · No. ${o.daily_number}`}</strong> <span className={`pill pill-${o.payment_status}`}>{o.payment_status === 'paid' ? `Paid${o.payment_method === 'delivery_app' ? ' in the app' : o.payment_method ? ` · ${o.payment_method}` : ''}` : 'Unpaid'}</span>
          <p>{summarizeItems(o.items).map(i => `${i.count} × ${i.name}`).join(', ')} · {money(o.total, o.currency)}</p>
          {o.note && <p>Note: {o.note}</p>}
          {o.payment_status !== 'paid' && o.payment_method && o.status !== 'awaiting_payment' && <p>Payment preference: {o.payment_method === 'cash' ? 'Cash' : o.payment_method === 'online' ? 'Online (not paid)' : 'Card in person'}</p>}
          {charging === o.id && <CardReader target={{order_id: o.id}} nothingDue={o.payment_status === 'paid'} onPaid={() => Promise.all([list.reload(), live.reload()])}/>}
          {o.fulfillment === 'delivery' && <p>{o.delivery_name} · <a href={`tel:${o.delivery_phone}`}>{o.delivery_phone}</a><br/>{o.delivery_address}</p>}
          {o.fulfillment === 'delivery' && !o.external_service && <Courier order={o} couriers={couriers} busy={busy} run={run} onChange={() => Promise.all([list.reload(), live.reload()])}/>}
          <small>{dateTime(o.created_at)}{({staff: ' · entered by staff', kiosk: ' · from the kiosk', self_checkout: ' · self-checkout'})[o.source] || ''}</small>
          {o.external_service && <span className="source-badge">via {sourceName(o.external_service)}{o.external_id && o.source === 'staff' ? ` #${o.external_id}` : ''}</span>}
        </div>
        {o.status === 'awaiting_payment' ? <div className="order-controls"><span className="pill">{o.source === 'guest' ? 'Waiting for online payment' : 'Being paid at the kiosk'}</span></div> : <div className="order-controls">
          <select aria-label={`Status of order ${o.id}`} value={o.status} disabled={busy} onChange={e => changeStatus(o.id, e.target.value)}>
            {orderStatuses.map(s => <option key={s} value={s}>{orderStatusLabel[s]}</option>)}
          </select>
          {o.status !== 'cancelled' && (o.payment_status === 'paid'
            ? <button className="text" disabled={busy} onClick={() => update(o.id, {payment_status: 'unpaid'}, '/payment', `Order #${o.id} marked unpaid.`)}>Mark unpaid</button>
            : <button className="secondary" disabled={busy} onClick={() => markPaid(o)}>Mark paid</button>)}
          {o.status !== 'cancelled' && o.payment_status !== 'paid' && charging !== o.id && <button className="text" onClick={() => setCharging(o.id)}>Card reader</button>}
        </div>}
      </div>) : <p>Orders will appear here when guests place them.</p>}
    </div>
    {dragged && <div className="drop-bar">
      {orderStatuses.filter(s => s !== dragged.status).map(s =>
        <div key={s} className={`drop-target${s === 'cancelled' ? ' danger' : ''}`} {...zone(`status:${s}`)}>{orderStatusLabel[s]}</div>)}
      {dragged.payment_status !== 'paid' && dragged.status !== 'cancelled' && <div className="drop-target" {...zone('paid')}>Paid</div>}
    </div>}
    {ghost}
  </section>;
}
