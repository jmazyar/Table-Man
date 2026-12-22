import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {dateTime, fulfillmentLabel, money, orderStatuses, orderStatusLabel, sourceName, summarizeItems} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useLive} from './live';
import CardReader from '../components/CardReader';

export default function Orders() {
  const [status, setStatus] = useState('');
  const [charging, setCharging] = useState(null);
  const list = useResource(`/orders${status ? `?status=${status}` : ''}`, {poll: 15000});
  const live = useLive();
  const {busy, message, run} = useAction();
  const update = (id, body, path = '') => run(async () => { await api(`/orders/${id}${path}`, send('PUT', body)); await Promise.all([list.reload(), live.reload()]); });

  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">SERVICE</p><h2>Orders</h2><p>The latest 200 orders. Use the reports tab to export older orders.</p></div>
      <div className="inline-controls">
        <label>Show<select value={status} onChange={e => setStatus(e.target.value)}><option value="">All orders</option>{orderStatuses.map(s => <option key={s} value={s}>{orderStatusLabel[s]}</option>)}</select></label>
        <button className="secondary" onClick={list.reload}>Refresh</button>
      </div>
    </div>
    {(message || list.error) && <p role="alert">{message || list.error}</p>}
    <div className="card">
      {!list.data ? <p role="status">Loading orders…</p> : list.data.length ? list.data.map(o => <div className="order" key={o.id}>
        <div>
          <strong>{fulfillmentLabel(o)} · Order #{o.id}</strong> <span className={`pill pill-${o.payment_status}`}>{o.payment_status === 'paid' ? `Paid${o.payment_method === 'delivery_app' ? ' in the app' : o.payment_method ? ` · ${o.payment_method}` : ''}` : 'Unpaid'}</span>
          <p>{summarizeItems(o.items).map(i => `${i.count} × ${i.name}`).join(', ')} · {money(o.total, o.currency)}</p>
          {o.note && <p>Note: {o.note}</p>}
          {o.payment_status !== 'paid' && o.payment_method && o.status !== 'awaiting_payment' && <p>Payment preference: {o.payment_method === 'cash' ? 'Cash' : o.payment_method === 'online' ? 'Online (not paid)' : 'Card in person'}</p>}
          {charging === o.id && <CardReader target={{order_id: o.id}} nothingDue={o.payment_status === 'paid'} onPaid={() => Promise.all([list.reload(), live.reload()])}/>}
          {o.fulfillment === 'delivery' && <p>{o.delivery_name} · <a href={`tel:${o.delivery_phone}`}>{o.delivery_phone}</a><br/>{o.delivery_address}</p>}
          <small>{dateTime(o.created_at)}{o.source === 'staff' ? ' · entered by staff' : ''}</small>
          {o.external_service && <span className="source-badge">via {sourceName(o.external_service)}{o.external_id && o.source === 'staff' ? ` #${o.external_id}` : ''}</span>}
        </div>
        {o.status === 'awaiting_payment' ? <div className="order-controls"><span className="pill">Waiting for online payment</span></div> : <div className="order-controls">
          <select aria-label={`Status of order ${o.id}`} value={o.status} disabled={busy} onChange={e => update(o.id, {status: e.target.value})}>
            {orderStatuses.map(s => <option key={s} value={s}>{orderStatusLabel[s]}</option>)}
          </select>
          {o.status !== 'cancelled' && (o.payment_status === 'paid'
            ? <button className="text" disabled={busy} onClick={() => update(o.id, {payment_status: 'unpaid'}, '/payment')}>Mark unpaid</button>
            : <button className="secondary" disabled={busy} onClick={() => update(o.id, {payment_status: 'paid', payment_method: o.payment_method === 'online' ? null : o.payment_method || null}, '/payment')}>Mark paid</button>)}
          {o.status !== 'cancelled' && o.payment_status !== 'paid' && charging !== o.id && <button className="text" onClick={() => setCharging(o.id)}>Card reader</button>}
        </div>}
      </div>) : <p>Orders will appear here when guests place them.</p>}
    </div>
  </section>;
}
