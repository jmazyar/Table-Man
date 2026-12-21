import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {countItems, money, summarizeItems, time} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useLive} from './live';
import Service from './Service';
import CardReader from '../components/CardReader';
import PrintedBill from './PrintedBill';

const statuses = ['available', 'occupied', 'reserved', 'cleaning'];
const METHOD_NAMES = {cash: 'cash', card: 'card', transfer: 'bank transfer', other: 'another way'};

/** Table grid with status, open bill and a panel to take orders and settle the bill. */
export default function Floor({restaurant}) {
  const tables = useResource('/tables', {poll: 10000});
  const menu = useResource('/menu');
  const live = useLive();
  const [selected, setSelected] = useState(null);
  const selectedTable = tables.data?.find(table => table.table_number === selected);
  function open(number) { setSelected(number); }
  async function refresh() { await Promise.all([tables.reload(), live.reload()]); }

  return <section className="floor">
    <div className="sectionhead">
      <div><p className="eyebrow">DINING ROOM</p><h2>Tables</h2><p>Select a table to change its status, take an order or settle the bill.</p></div>
      <button className="secondary" onClick={refresh}>Refresh</button>
    </div>
    <Service compact/>
    {tables.error && <p role="alert">{tables.error}</p>}
    {!tables.data ? <p role="status">Loading tables…</p> : <div className="floor-grid">
      {tables.data.map(table => <button key={table.table_number} className={`floor-table floor-${table.status} ${selected === table.table_number ? 'selected' : ''}`}
        onClick={() => open(table.table_number)}
        aria-label={`Table ${table.table_number}, ${table.status}, ${table.active_orders} active orders, ${table.open_requests} requests`}>
        <strong>Table {table.table_number}</strong>
        <span>{table.status}</span>
        <small>{table.active_orders} active · {table.open_requests} requests</small>
        {table.unpaid_total > 0 && <small className="unpaid">Open bill {money(table.unpaid_total, restaurant.currency)}</small>}
        {table.upcoming_reservation && <small>Booked: {table.upcoming_reservation}</small>}
        {table.open_requests > 0 && <span className="dot" aria-hidden="true"/>}
      </button>)}
    </div>}
    {selectedTable && <TablePanel key={selected} table={selectedTable} restaurant={restaurant} menu={menu.data || []}
      onClose={() => setSelected(null)} onChange={refresh}/>}
  </section>;
}

function TablePanel({table, restaurant, menu, onClose, onChange}) {
  const number = table.table_number;
  const [cart, setCart] = useState([]);
  const [note, setNote] = useState('');
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState('');
  const {busy, message, run} = useAction();
  const bill = useResource(`/tables/${number}/bill`, {poll: 15000});
  const checkout = useResource('/checkout');
  const [printing, setPrinting] = useState(false);
  const available = menu.filter(item => item.available);
  const categoryOf = item => item.category?.trim() || 'Other';
  const categories = [...new Set(available.map(categoryOf))];
  // Search wins over the category filter, so staff can type a dish name from any category.
  const q = query.trim().toLowerCase();
  const items = q ? available.filter(item => `${item.name} ${item.category}`.toLowerCase().includes(q))
    : category ? available.filter(item => categoryOf(item) === category) : available;
  const total = cart.reduce((sum, id) => sum + (menu.find(item => item.id === id)?.price || 0), 0);

  const changeStatus = status => run(async () => { await api(`/tables/${number}`, send('PUT', {status})); await onChange(); });
  const placeOrder = () => run(async () => {
    const result = await api('/orders', send('POST', {table_number: number, items: cart, fulfillment: 'table', note}));
    setCart([]); setNote(''); setPrinting(false);
    await Promise.all([onChange(), bill.reload()]);
    return result;
  }, 'Order sent to the kitchen.');
  const settle = async method => await ask(`Record payment by ${METHOD_NAMES[method]} for table ${number} and mark it for cleaning?`, {action: 'Settle bill'}) && run(async () => {
    await api(`/tables/${number}/settle`, send('POST', {payment_method: method}));
    setPrinting(false);
    await Promise.all([onChange(), bill.reload()]);
  }, 'Bill settled. The table is marked for cleaning.');
  const remove = id => setCart(previous => { const next = [...previous]; next.splice(next.indexOf(id), 1); return next; });

  return <div className="floor-panel card">
    <div className="sectionhead">
      <div><p className="eyebrow">SELECTED TABLE</p><h3>Table {number}</h3><p>Status: {table.status}</p></div>
      <button className="secondary" onClick={onClose}>Close</button>
    </div>
    {message && <p role="status">{message}</p>}
    <div className="floor-statuses" aria-label="Table status">
      {statuses.map(status => <button key={status} className={table.status === status ? '' : 'secondary'} aria-pressed={table.status === status} disabled={busy} onClick={() => changeStatus(status)}>{status}</button>)}
    </div>
    <div className="floor-columns">
      <div>
        <h3>Take an order</h3>
        <p>Select dishes to send them to the kitchen for this table.</p>
        {available.length > 8 && <div className="floor-filters">
          <input type="search" aria-label="Search dishes" placeholder="Search dishes" value={query} onChange={e => setQuery(e.target.value)}/>
          {categories.length > 1 && <div className="segmented" role="group" aria-label="Category">
            {['', ...categories].map(c => <button type="button" key={c || 'all'} className={category === c && !q ? '' : 'secondary'}
              aria-pressed={category === c && !q} onClick={() => { setCategory(c); setQuery(''); }}>{c || 'All'}</button>)}
          </div>}
        </div>}
        <div className="floor-menu">
          {items.map(item => <button key={item.id} className="secondary" disabled={busy || cart.length >= 100} onClick={() => setCart([...cart, item.id])}>
            <span>{item.name}</span><strong>{money(item.price, restaurant.currency)}</strong>
          </button>)}
        </div>
        {!items.length && <p>{q ? `No dishes match “${query}”.` : 'No available menu items.'}</p>}
        {cart.length > 0 && <div className="floor-cart">
          {countItems(cart).map(({id, count}) => <div key={id}><span>{count} × {menu.find(entry => entry.id === id)?.name || 'Unavailable item'}</span>
            <button className="text" disabled={busy} onClick={() => remove(id)}>Remove one</button></div>)}
          <label>Kitchen note<input value={note} maxLength="300" onChange={e => setNote(e.target.value)} placeholder="e.g. no onions, allergy"/></label>
          <strong>Total {money(total, restaurant.currency)}{restaurant.tax_added && restaurant.tax_rate > 0 ? ` + ${restaurant.tax_label || 'tax'}` : ''}</strong>
        </div>}
        <button disabled={busy || !cart.length} onClick={placeOrder}>{busy ? 'Saving…' : 'Send order to kitchen'}</button>
      </div>
      <div className="bill">
        <h3>Open bill</h3>
        {!bill.data ? <p role="status">Loading bill…</p> : bill.data.orders.length === 0 ? <p>No unpaid orders.</p> : <>
          {bill.data.orders.map(order => <div className="bill-order" key={order.id}>
            <div><strong>#{order.id}</strong> <small>{time(order.created_at)} · {order.status}</small></div>
            <ul>{summarizeItems(order.items).map(({name, count}) => <li key={name}>{count} × {name}</li>)}</ul>
            <span>{money(order.total, order.currency)}</span>
          </div>)}
          {bill.data.totals.map(t => <p className="bill-total" key={t.currency}>Total <strong>{money(t.total, t.currency)}</strong></p>)}
          {printing ? <PrintedBill number={number} printer={checkout.data?.receipt_printer} onClose={() => setPrinting(false)}/>
            : <button className="secondary" onClick={() => setPrinting(true)}>Print bill</button>}
          <div className="guest-actions">
            {restaurant.accept_cash && <button disabled={busy} onClick={() => settle('cash')}>Paid in cash</button>}
            {restaurant.accept_card && <button disabled={busy} onClick={() => settle('card')}>Paid by card</button>}
            {checkout.data?.bank && <button disabled={busy} onClick={() => settle('transfer')}>Paid by bank transfer</button>}
            <button className="secondary" disabled={busy} onClick={() => settle('other')}>Paid (other)</button>
          </div>
          <small>Settling records payment, completes served orders and closes the table's requests. It does not process a payment; a card reader below does.</small>
        </>}
        {bill.data && <CardReader target={{table_number: number}} nothingDue={bill.data.orders.length === 0} onPaid={() => Promise.all([onChange(), bill.reload()])}/>}
      </div>
    </div>
  </div>;
}
