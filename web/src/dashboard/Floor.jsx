import React, {useCallback, useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {requestId, useConnection} from '../lib/connection';
import {countItems, DELIVERY_APPS, money, sourceName, summarizeItems, time} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useLive} from './live';
import Service from './Service';
import CardReader from '../components/CardReader';
import PrintedBill from './PrintedBill';
import '../styles/floor.css';

const statuses = ['available', 'occupied', 'reserved', 'cleaning'];
const METHOD_NAMES = {cash: 'cash', card: 'card', transfer: 'bank transfer', other: 'another way'};
const PAID = {cash: 'Cash payment', card: 'Card payment', transfer: 'Bank transfer', other: 'Payment'};

// Orders being typed are kept on this device until they are sent, one per table and one for the
// delivery app panel.
const DRAFT = 'tableman-order-draft-';
const tableDraft = number => `${DRAFT}table-${number}`;
const APP_DRAFT = `${DRAFT}app`;
const UNSURE = 'TableMan could not be reached, so this order may or may not have reached the kitchen. '
  + 'It is kept here: send it again when the connection is back. It will not be sent twice.';
const capital = text => text.charAt(0).toUpperCase() + text.slice(1);

/** Table grid with status, open bill and a panel to take orders and settle the bill. */
export default function Floor({restaurant}) {
  const tables = useResource('/tables', {poll: 10000});
  const menu = useResource('/menu');
  const live = useLive();
  const {online} = useConnection();
  const [selected, setSelected] = useState(null);
  const [appOrder, setAppOrder] = useState(false);
  const selectedTable = tables.data?.find(table => table.table_number === selected);
  function open(number) { setAppOrder(false); setSelected(number); }
  async function refresh() { await Promise.all([tables.reload(), live.reload()]); }

  return <section className="floor">
    <div className="sectionhead">
      <div><p className="eyebrow">DINING ROOM</p><h2>Tables</h2><p>Select a table to change its status, take an order or settle the bill.</p></div>
      <div className="head-actions">
        <button className="secondary" onClick={() => { setSelected(null); setAppOrder(true); }}>Order from an app</button>
        <button className="secondary" onClick={refresh}>Refresh</button>
      </div>
    </div>
    <Service compact/>
    {/* Without a connection the bar at the top says so, and the last tables stay shown. */}
    {tables.error && online && <p role="alert">{tables.error}</p>}
    {!tables.data ? <p role="status">Loading tables…</p> : <div className="floor-grid">
      {tables.data.map(table => {
        const waiting = readDraft(tableDraft(table.table_number))?.cart.length > 0;
        return <button key={table.table_number} className={`floor-table floor-${table.status} ${selected === table.table_number ? 'selected' : ''}`}
          onClick={() => open(table.table_number)}
          aria-label={`Table ${table.table_number}, ${table.status}, ${table.active_orders} active orders, ${table.open_requests} requests${waiting ? ', an order not sent yet' : ''}`}>
          <strong>Table {table.table_number}</strong>
          <span>{table.status}</span>
          <small>{table.active_orders} active · {table.open_requests} requests</small>
          {table.unpaid_total > 0 && <small className="unpaid">Open bill {money(table.unpaid_total, restaurant.currency)}</small>}
          {table.upcoming_reservation && <small>Booked: {table.upcoming_reservation}</small>}
          {waiting && <small className="draft-flag">Order not sent yet</small>}
          {table.open_requests > 0 && <span className="dot" aria-hidden="true"/>}
        </button>;
      })}
    </div>}
    {selectedTable && <TablePanel key={selected} table={selectedTable} restaurant={restaurant} menu={menu.data || []}
      onClose={() => setSelected(null)} onChange={refresh}/>}
    {appOrder && <AppOrderPanel restaurant={restaurant} menu={menu.data || []} onClose={() => setAppOrder(false)} onChange={refresh}/>}
  </section>;
}

/** The draft under `key`, if one was kept. */
function readDraft(key) {
  try {
    const saved = JSON.parse(localStorage.getItem(key));
    return saved && Array.isArray(saved.cart) && saved.request_id ? saved : null;
  } catch { return null; }
}

/** An order being typed, kept on this device until it is sent, so that closing the panel,
 * reloading the page or losing the connection does not lose it. It carries a code (request_id)
 * that is sent with it: sent again after a lost answer, TableMan returns the order it already has
 * instead of making a second one. A new code comes only with the next order. `blank` holds the
 * other fields and their empty values. */
function useDraft(key, blank) {
  const fresh = keep => ({...blank, ...keep, cart: [], request_id: requestId()});
  const [draft, setDraft] = useState(() => { const saved = readDraft(key); return saved ? {...blank, ...saved} : fresh(); });
  // When a kept order was found on opening, so staff see that it is not sent yet.
  const [restored, setRestored] = useState(() => readDraft(key)?.cart.length ? readDraft(key).saved_at : null);
  const update = useCallback(change => setDraft(previous => {
    const next = {...previous, ...(typeof change === 'function' ? change(previous) : change), saved_at: Date.now()};
    const worth = next.cart.length || next.tried || Object.keys(blank).some(field => next[field] && next[field] !== blank[field]);
    if (worth) localStorage.setItem(key, JSON.stringify(next)); else localStorage.removeItem(key);
    return next;
  }), [key]);
  /** Starts the next order, keeping the fields in `keep` (such as the delivery app). */
  const clear = useCallback((keep = {}) => { localStorage.removeItem(key); setDraft(fresh(keep)); setRestored(null); }, [key]);
  const setCart = useCallback(next => update(previous => ({cart: typeof next === 'function' ? next(previous.cart) : next})), [update]);
  return {draft, update, clear, setCart, restored};
}

/** Sends a draft as an order. Without an answer from TableMan the draft stays, remembering what
 * was tried, and the message says plainly that sending it again is safe. */
async function sendDraft(draft, update, body) {
  try {
    return await api('/orders', send('POST', {...body, request_id: draft.request_id}));
  } catch (e) {
    if (!e.offline) throw e;
    if (!draft.tried) update({tried: JSON.stringify(body)});
    throw Error(UNSURE);
  }
}

/** What to tell staff once TableMan answered. An order that had already arrived is returned as it
 * was first sent; dishes changed after that first try are not in it, so staff are told to check. */
function sentMessage(result, draft, body, what = 'Order') {
  if (!result.repeated) return `${what} #${result.id} sent to the kitchen.`;
  if (draft.tried && draft.tried !== JSON.stringify(body)) {
    return `${what} #${result.id} had already reached the kitchen as first sent. Your later changes were not added: check the order and send them as a new order.`;
  }
  return `${what} #${result.id} had already reached the kitchen. It was not sent twice.`;
}

function TablePanel({table, restaurant, menu, onClose, onChange}) {
  const number = table.table_number;
  const {draft, update, clear, setCart, restored} = useDraft(tableDraft(number), {note: ''});
  const {busy, message, run} = useAction();
  const ordering = useAction();
  const bill = useResource(`/tables/${number}/bill`, {poll: 15000});
  const checkout = useResource('/checkout');
  const [printing, setPrinting] = useState(false);

  const changeStatus = status => run(async () => { await api(`/tables/${number}`, send('PUT', {status})); await onChange(); }, `Table ${number} marked ${status}.`);
  async function placeOrder() {
    const body = {table_number: number, items: draft.cart, fulfillment: 'table', note: draft.note};
    let done = '';
    const sent = await ordering.run(async () => {
      const result = await sendDraft(draft, update, body);
      done = sentMessage(result, draft, body);
      clear(); setPrinting(false);
      await Promise.all([onChange(), bill.reload()]);
    });
    if (sent) ordering.setMessage(done);
  }
  const settle = async method => await ask(`Record payment by ${METHOD_NAMES[method]} for table ${number} and mark it for cleaning?`, {action: 'Settle bill'}) && run(async () => {
    await api(`/tables/${number}/settle`, send('POST', {payment_method: method}));
    setPrinting(false);
    await Promise.all([onChange(), bill.reload()]);
  }, `${PAID[method]} recorded. Bill settled. The table is marked for cleaning.`);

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
      <div className="floor-order">
        <h3>Take an order</h3>
        <p>Tap dishes to add them, check the order, then send it to the kitchen.</p>
        <Restored at={restored} draft={draft} onStartOver={() => { clear(); ordering.setMessage(''); }}/>
        <DishPicker menu={menu} restaurant={restaurant} cart={draft.cart} setCart={setCart} busy={ordering.busy}>
          <label>Kitchen note<input value={draft.note} maxLength="300" onChange={e => update({note: e.target.value})} placeholder="e.g. no onions, allergy"/></label>
        </DishPicker>
        <SendBar cart={draft.cart} menu={menu} restaurant={restaurant} busy={ordering.busy} message={ordering.message}
          label="Send order to kitchen" onSend={placeOrder}/>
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

/** Says that an order kept on this device from earlier is not sent yet, with a way to drop it. */
function Restored({at, draft, onStartOver}) {
  if (!at || !draft.cart.length) return null;
  return <p className="floor-draft-note">
    <span>Not sent yet: this order was kept on this device{Number.isFinite(at) ? ` at ${time(at)}` : ''}.</span>
    <button type="button" className="text" onClick={onStartOver}>Start over</button>
  </p>;
}

/** What is in the order, its total and the send button, kept in reach at the bottom on phones.
 * The message after sending shows here, next to the button. */
function SendBar({cart, menu, restaurant, busy, message, label, disabled = false, onSend}) {
  const total = cart.reduce((sum, id) => sum + (menu.find(item => item.id === id)?.price || 0), 0);
  const tax = restaurant.tax_added && restaurant.tax_rate > 0 ? ` + ${restaurant.tax_label || 'tax'}` : '';
  return <div className="floor-send">
    {message && <p role="status" className={`floor-send-message${message === UNSURE ? ' unsure' : ''}`}>{message}</p>}
    <div className="floor-send-row">
      <span className="floor-send-summary">{cart.length
        ? <><b>{cart.length} {cart.length === 1 ? 'item' : 'items'}</b> · Total {money(total, restaurant.currency)}{tax}</>
        : 'No dishes yet'}</span>
      <button disabled={busy || disabled || !cart.length} onClick={onSend}>{busy ? 'Sending…' : label}</button>
    </div>
  </div>;
}

/** The menu as buttons, with category buttons whenever there is more than one category and a
 * search for longer menus, and what was picked so far. */
function DishPicker({menu, restaurant, cart, setCart, busy, children}) {
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState('');
  const available = menu.filter(item => item.available);
  const categoryOf = item => item.category?.trim() || 'Other';
  const categories = [...new Set(available.map(categoryOf))];
  const searchable = available.length > 8;
  // Search wins over the category filter, so staff can type a dish name from any category.
  const q = searchable ? query.trim().toLowerCase() : '';
  const items = q ? available.filter(item => `${item.name} ${item.category}`.toLowerCase().includes(q))
    : category ? available.filter(item => categoryOf(item) === category) : available;
  const remove = id => setCart(previous => { const next = [...previous]; next.splice(next.indexOf(id), 1); return next; });
  return <>
    {(searchable || categories.length > 1) && <div className="floor-filters">
      {searchable && <input type="search" aria-label="Search dishes" placeholder="Search dishes" value={query} onChange={e => setQuery(e.target.value)}/>}
      {categories.length > 1 && <div className="segmented" role="group" aria-label="Category">
        {['', ...categories].map(c => <button type="button" key={c || 'all'} className={category === c && !q ? '' : 'secondary'}
          aria-pressed={category === c && !q} onClick={() => { setCategory(c); setQuery(''); }}>{c || 'All'}</button>)}
      </div>}
    </div>}
    <div className="floor-menu">
      {items.map(item => {
        const count = cart.filter(id => id === item.id).length;
        return <button key={item.id} className={count ? 'secondary picked' : 'secondary'} disabled={busy || cart.length >= 100} onClick={() => setCart(previous => [...previous, item.id])}
          aria-label={`Add ${item.name}${count ? `, ${count} in the order` : ''}`}>
          <span>{item.name}</span><strong>{money(item.price, restaurant.currency)}</strong>
          {count > 0 && <b className="picked-count" aria-hidden="true">{count}</b>}
        </button>;
      })}
    </div>
    {!items.length && <p>{q ? `No dishes match “${query}”.` : 'No available menu items.'}</p>}
    {cart.length > 0 && <div className="floor-cart">
      <h4>The order so far</h4>
      {countItems(cart).map(({id, count}) => {
        const name = menu.find(entry => entry.id === id)?.name || 'Unavailable item';
        return <div key={id} className="cart-line"><span>{name}</span>
          <span className="stepper">
            <button type="button" className="secondary" disabled={busy} aria-label={`Remove one ${name}`} onClick={() => remove(id)}>−</button>
            <b aria-label={`${count} in the order`}>{count}</b>
            <button type="button" className="secondary" disabled={busy || cart.length >= 100} aria-label={`Add one ${name}`} onClick={() => setCart(previous => [...previous, id])}>+</button>
          </span>
        </div>;
      })}
      {children}
    </div>}
  </>;
}

/** An order that came in on a delivery app's own tablet, typed in for the kitchen: one tap for the
 * app, then the dishes. It is paid in the app and a courier collects it; the order number is
 * optional, and stops the same order being typed in twice. */
function AppOrderPanel({restaurant, menu, onClose, onChange}) {
  const {draft, update, clear, setCart, restored} = useDraft(APP_DRAFT, {app: localStorage.getItem('tableman-last-app') || '', number: ''});
  const {app, number} = draft;
  const [more, setMore] = useState(false);
  const {busy, message, setMessage, run} = useAction();
  const country = restaurant.country_code;
  const local = DELIVERY_APPS.filter(([, , countries]) => country && countries.split(' ').includes(country));
  const offered = more || !local.length ? DELIVERY_APPS : local;
  const choose = id => { update({app: id}); localStorage.setItem('tableman-last-app', id); };
  async function placeOrder() {
    const body = {items: draft.cart, fulfillment: 'takeaway', app, app_order: number.trim() || null};
    let done = '';
    const sent = await run(async () => {
      const result = await sendDraft(draft, update, body);
      done = sentMessage(result, draft, body, `${capital(sourceName(app))} order`);
      clear({app});
      await onChange();
    });
    if (sent) setMessage(done);
  }

  return <div className="floor-panel card">
    <div className="sectionhead">
      <div><p className="eyebrow">DELIVERY APP</p><h3>Order from an app</h3><p>Already paid in the app; a courier collects it.</p></div>
      <button className="secondary" onClick={onClose}>Close</button>
    </div>
    <div className="segmented app-choice" role="group" aria-label="Delivery app">
      {offered.map(([id, name]) => <button type="button" key={id} className={app === id ? '' : 'secondary'} aria-pressed={app === id} onClick={() => choose(id)}>{name}</button>)}
      {!offered.some(([id]) => id === app) && app && app !== 'other' && <button type="button" aria-pressed="true" onClick={() => choose(app)}>{sourceName(app)}</button>}
      <button type="button" className={app === 'other' ? '' : 'secondary'} aria-pressed={app === 'other'} onClick={() => choose('other')}>Other app</button>
      {local.length > 0 && !more && <button type="button" className="text" onClick={() => setMore(true)}>More apps</button>}
    </div>
    <Restored at={restored} draft={draft} onStartOver={() => { clear({app}); setMessage(''); }}/>
    <DishPicker menu={menu} restaurant={restaurant} cart={draft.cart} setCart={setCart} busy={busy}>
      <label>App order number (optional)<input value={number} maxLength="60" inputMode="text" autoComplete="off" onChange={e => update({number: e.target.value})} placeholder="e.g. 4821"/></label>
    </DishPicker>
    <SendBar cart={draft.cart} menu={menu} restaurant={restaurant} busy={busy} message={message} disabled={!app}
      label={app ? 'Send to kitchen' : 'Choose the app first'} onSend={placeOrder}/>
  </div>;
}
