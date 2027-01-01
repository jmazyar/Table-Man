import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {fulfillmentLabel, minutesAgo, courierStatusLabel, orderStatusLabel, sourceName, summarizeItems, time} from '../lib/format';
import {useResource} from '../lib/hooks';
import {useDragDrop} from '../lib/drag';
import {useLive} from './live';

const next = {new: ['accepted', 'Accept'], accepted: ['preparing', 'Start preparing'], preparing: ['ready', 'Mark ready'], ready: ['completed', 'Mark served']};
/** How a moved ticket is confirmed, by its new stage. */
const moved = {accepted: 'accepted', preparing: 'is being prepared', ready: 'marked ready', completed: 'marked served', cancelled: 'rejected'};
const columns = [['new', 'New'], ['accepted', 'Accepted'], ['preparing', 'Preparing'], ['ready', 'Ready']];

/** Order tickets grouped by stage. Tickets older than 20 minutes are highlighted. With a kitchen
 * printer, accepted orders print as tickets, and any ticket can be printed again. A ticket moves
 * with its button, or by dragging it to another stage (hold it first on a touch screen). */
export default function Kitchen({standalone = false}) {
  const live = useLive();
  // Self-checkout goods are already in the guest's hands: nothing for the kitchen to make.
  const orders = live.orders.filter(order => order.source !== 'self_checkout');
  const {reload, error} = live;
  const printers = useResource('/checkout');
  const printer = printers.data?.kitchen_printer;
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(null);
  async function advance(id, status) {
    setBusy(id);
    try { await api(`/orders/${id}`, send('PUT', {status})); await reload(); setMessage(`Order #${id} ${moved[status] || 'moved'}.`); }
    catch (e) { setMessage(`Order #${id} could not be moved. ${e.message}`); }
    finally { setBusy(null); }
  }
  async function reprint(id) {
    setBusy(id);
    try { await api(`/orders/${id}/ticket`, send('POST', {})); setMessage(`Ticket #${id} is printing.`); }
    catch (e) { setMessage(`Ticket #${id} did not print. ${e.message}`); }
    finally { setBusy(null); }
  }
  const reject = async id => { if (await ask(`Reject order #${id}?`, {action: 'Reject order', danger: true})) advance(id, 'cancelled'); };
  const {drag, source, zone, ghost} = useDragDrop((id, status) => status === 'cancelled' ? reject(id) : advance(id, status));
  const Heading = standalone ? 'h1' : 'h2';
  return <section className="kitchen">
    <div className="sectionhead">
      <div><p className="eyebrow">ORDER QUEUE</p><Heading>Kitchen display</Heading><p>{orders.length} active orders. Updates every 10 seconds. Drag a ticket to move it.</p></div>
      <button className="secondary" onClick={reload}>Refresh</button>
    </div>
    {(message || error) && <p role="status">{message || error}</p>}
    <div className="kitchen-board">
      {columns.map(([status, label]) => {
        const tickets = orders.filter(order => order.status === status);
        return <div className="kitchen-column" key={status} {...zone(status)}>
          <h3>{label} <span className="count">{tickets.length}</span></h3>
          {tickets.length ? tickets.map(order => {
            const age = minutesAgo(order.created_at);
            return <article className={`card kitchen-ticket ${age >= 20 ? 'late' : ''}`} key={order.id} {...source(order.id, `#${order.id} · ${fulfillmentLabel(order)}`, status)}>
              <div className="ticket-head"><strong>#{order.id}{order.daily_number != null && ` · No. ${order.daily_number}`} · {fulfillmentLabel(order)}{({kiosk: ' · kiosk', self_checkout: ' · self-checkout'})[order.source]}</strong><span className="table-pill">{age} min</span></div>
              <small>{time(order.created_at)} · {orderStatusLabel[order.status]}{order.source === 'staff' ? ' · by staff' : ''}</small>
              {order.external_service && <span className="source-badge">via {sourceName(order.external_service)}{order.external_id && order.source === 'staff' ? ` #${order.external_id}` : ''}</span>}
              <ul>{summarizeItems(order.items).map(item => <li key={item.name}><b>{item.count}×</b> {item.name}</li>)}</ul>
              {order.note && <p className="ticket-note">Note: {order.note}</p>}
              {order.courier_status && <p className="ticket-courier">{courierStatusLabel[order.courier_status]}</p>}
              <div className="guest-actions">
                <button disabled={busy === order.id} onClick={() => advance(order.id, next[status][0])}>{next[status][1]}</button>
                {printer && status !== 'new' && <button className="text" disabled={busy === order.id} onClick={() => reprint(order.id)}>Print ticket</button>}
                {status === 'new' && <button className="secondary" disabled={busy === order.id} onClick={() => reject(order.id)}>Reject</button>}
              </div>
            </article>;
          }) : <p className="empty">Nothing here.</p>}
        </div>;
      })}
    </div>
    {drag && <div className="drop-bar">
      <div className="drop-target" {...zone('completed')}>Served</div>
      {drag.origin === 'new' && <div className="drop-target danger" {...zone('cancelled')}>Reject</div>}
    </div>}
    {ghost}
  </section>;
}
