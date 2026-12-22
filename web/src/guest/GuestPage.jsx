import React, {Suspense, lazy, useEffect, useMemo, useRef, useState} from 'react';
import {api, send} from '../lib/api';
import {countItems, direction, money, preferredLanguage, translator} from '../lib/format';
import {useStoredList} from '../lib/hooks';
import {useGuestBrand} from '../lib/brand';
import Booking from './Booking';
import MyOrders, {returnUrl} from './MyOrders';
import Waitlist from './Waitlist';

// The camera library is large, so it loads only when a guest opens the scanner.
const Scanner = lazy(() => import('../components/Scanner'));

const tabFromHash = () => ({'#book': 'book', '#wait': 'wait'})[location.hash] || 'order';
const LANGUAGE_KEY = 'tableman_language';

/** The restaurant's public page: menu and ordering, table service, reservations and the waitlist. */
export default function GuestPage({slug, initialTable, reservationToken, waitToken}) {
  const [restaurant, setRestaurant] = useState(null);
  const [error, setError] = useState('');
  const [scanner, setScanner] = useState(false);
  const [tab, setTab] = useState(tabFromHash);
  const [lang, setLang] = useState(null);
  const table = initialTable;

  useEffect(() => {
    const sync = () => setTab(tabFromHash());
    window.addEventListener('hashchange', sync);
    return () => window.removeEventListener('hashchange', sync);
  }, []);
  useEffect(() => {
    api(`/public/${encodeURIComponent(slug)}`).then(r => {
      if (initialTable !== null && (!Number.isInteger(initialTable) || initialTable < 1 || initialTable > r.tables_count)) throw Error('This table is unavailable');
      setRestaurant(r);
      // The guest's earlier choice, else their phone's language if the menu has it.
      const offered = [r.menu_languages.base, ...r.menu_languages.extra];
      const chosen = localStorage.getItem(LANGUAGE_KEY);
      setLang(offered.includes(chosen) ? chosen : preferredLanguage(offered) || r.menu_languages.base);
    }).catch(e => setError(e.message));
  }, [slug, initialTable]);
  useEffect(() => {
    document.title = restaurant ? `${restaurant.name} | TableMan` : 'TableMan';
    return () => { document.title = 'TableMan'; };
  }, [restaurant]);
  useEffect(() => {
    if (!restaurant) return;
    if (location.hash === '#book' || location.hash === '#wait') document.getElementById(location.hash.slice(1))?.scrollIntoView();
    else if (table !== null && location.hash === '#guest-menu') document.getElementById('guest-menu')?.scrollIntoView();
  }, [restaurant]);

  const brand = useGuestBrand(restaurant);

  if (!restaurant) return <div className="error-page"><h1>{error ? 'Unable to open menu' : 'Loading menu…'}</h1><p>{error}</p></div>;
  const layout = restaurant.guest_layout || 'classic';
  // The minimal layout has a plain title, with the title photo beside it rather than behind it.
  const plain = layout === 'minimal';
  const languages = restaurant.menu_languages;
  const choose = code => { localStorage.setItem(LANGUAGE_KEY, code); setLang(code); };
  const tabs = restaurant.reservations_enabled || restaurant.waitlist_enabled;
  return <div className={`guest theme-${brand.theme} layout-${layout}${brand.dark ? ' guest-dark' : ''}`}>
    <div className={`guest-hero hero-style-${brand.pattern}`} style={plain ? undefined : {
      backgroundColor: brand.hero,
      backgroundImage: restaurant.hero_image_url ? `linear-gradient(90deg, rgba(10, 25, 16, .82), rgba(10, 25, 16, .45)), url("${restaurant.hero_image_url}")` : undefined,
      // A photo replaces the style's pattern, so the pattern's tile size must not apply to it.
      ...(restaurant.hero_image_url ? {backgroundSize: 'cover', backgroundPosition: 'center'} : {}),
    }}>
      <div>{restaurant.logo_url && <img className="guest-logo" src={restaurant.logo_url} alt=""/>}
        <p className="eyebrow">WELCOME TO</p><h1>{restaurant.name}</h1><p>{restaurant.hero_message}</p>
        {(restaurant.address || restaurant.phone) && <p className="guest-contact">
          {restaurant.address}{restaurant.address && restaurant.phone ? ' · ' : ''}{restaurant.phone && <a href={`tel:${restaurant.phone.replace(/[^+\d]/g, '')}`}>{restaurant.phone}</a>}
          {restaurant.address && <> · <a href={`https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(`${restaurant.name}, ${restaurant.address}`)}`} target="_blank" rel="noreferrer">Directions</a></>}
        </p>}
      </div>
      {plain && restaurant.hero_image_url ? <img className="guest-hero-photo" src={restaurant.hero_image_url} alt=""/>
        : <div className="guest-hero-mark" aria-hidden="true">✳</div>}
    </div>
    {languages.extra.length > 0 && <nav className="language-switch" aria-label="Menu language">
      {[languages.base, ...languages.extra].map(code => <button key={code} type="button" lang={code} className={code === lang ? '' : 'secondary'}
        aria-pressed={code === lang} onClick={() => choose(code)}>{languages.names[code] || code}</button>)}
    </nav>}
    {tabs && <nav className="guest-tabs" aria-label="Guest page">
      <a href="#guest-menu" aria-current={tab === 'order' ? 'page' : undefined}>{restaurant.ordering_enabled ? 'Order food' : 'Menu'}</a>
      {restaurant.reservations_enabled && <a href="#book" aria-current={tab === 'book' ? 'page' : undefined}>Reservations</a>}
      {restaurant.waitlist_enabled && <a href="#wait" aria-current={tab === 'wait' ? 'page' : undefined}>Waitlist</a>}
    </nav>}
    <div className="guest-actions guest-quick-actions">
      {restaurant.google_review_url && <a className="button-link review-link" href={restaurant.google_review_url} target="_blank" rel="noopener noreferrer">Review us on Google</a>}
      {table === null && <button className="secondary" onClick={() => setScanner(true)}>Scan table QR</button>}
    </div>
    <div hidden={tab !== 'order' && tabs}><OrderView slug={slug} restaurant={restaurant} table={table} lang={lang}/></div>
    {restaurant.reservations_enabled && <div hidden={tab !== 'book'}><Booking slug={slug} restaurant={restaurant} reservationToken={reservationToken}/></div>}
    {(restaurant.waitlist_enabled || waitToken) && <div hidden={tab !== 'wait'}><Waitlist slug={slug} restaurant={restaurant} initialToken={waitToken} shown={tab === 'wait'}/></div>}
    {scanner && <Suspense fallback={<div className="modal-backdrop"><p role="status" className="scanner-panel">Starting camera…</p></div>}><Scanner slug={slug} onClose={() => setScanner(false)}/></Suspense>}
  </div>;
}

function OrderView({slug, restaurant, table, lang}) {
  const [cart, setCart] = useState([]);
  const [message, setMessage] = useState('');
  const [serviceMessage, setServiceMessage] = useState('');
  const [fulfillment, setFulfillment] = useState('takeaway');
  const [paymentMethod, setPaymentMethod] = useState('');
  const [delivery, setDelivery] = useState({name: '', phone: '', address: ''});
  const [note, setNote] = useState('');
  const [query, setQuery] = useState('');
  const [stored, setStored] = useStoredList(`tableman_orders_${slug}`);
  const pending = useRef(false);
  const currency = restaurant.currency;
  // With guest ordering off, the page shows the menu and table service only.
  const ordering = restaurant.ordering_enabled;
  const typeLabel = table !== null ? `Table ${table}` : ({delivery: 'Delivery', eat_in: 'Eat in', takeaway: 'Takeaway'})[fulfillment];

  const t = useMemo(() => translator(restaurant.menu_languages, lang), [restaurant.menu_languages, lang]);
  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q ? restaurant.menu.filter(item => `${item.name} ${item.description} ${item.category} ${t.name(item)} ${t.description(item)} ${t.category(item.category)}`
      .toLowerCase().includes(q)) : restaurant.menu;
  }, [query, restaurant.menu, t]);
  const categories = [...new Set(visible.map(item => item.category?.trim() || 'Other'))];
  const total = cart.reduce((sum, id) => sum + (restaurant.menu.find(i => i.id === id)?.price || 0), 0);
  // Tax added on top of menu prices, per dish and rounded as the server does (orders.rs).
  const addedRate = restaurant.tax_added && restaurant.tax_rate > 0 ? restaurant.tax_rate : 0;
  const tax = addedRate ? cart.reduce((sum, id) => sum + Math.floor(((restaurant.menu.find(i => i.id === id)?.price || 0) * addedRate + 5000) / 10000), 0) : 0;
  const taxName = `${restaurant.tax_label || 'Tax'} ${(addedRate / 100).toLocaleString(undefined, {maximumFractionDigits: 2})} %`;
  const add = id => setCart(previous => previous.length >= 100 ? previous : [...previous, id]);
  const removeOne = id => setCart(previous => { const next = [...previous]; next.splice(next.indexOf(id), 1); return next; });

  async function requestService(type) {
    try {
      await api(`/public/${encodeURIComponent(slug)}/requests`, send('POST', {table_number: table, request_type: type}));
      setServiceMessage('Your request was sent. Someone will be with you shortly.');
    } catch (e) { setServiceMessage(e.message); }
  }

  async function order() {
    if (pending.current) return;
    if ((restaurant.accept_cash || restaurant.accept_card || restaurant.online_payment) && !paymentMethod) { setMessage('Choose how you will pay.'); return; }
    if (table === null && fulfillment === 'delivery' && (!delivery.name.trim() || !delivery.phone.trim() || !delivery.address.trim())) {
      setMessage('Enter your name, phone number and delivery address.'); return;
    }
    pending.current = true;
    setMessage('Sending order…');
    try {
      const result = await api(`/public/${encodeURIComponent(slug)}/orders`, send('POST', {
        table_number: table, items: cart, fulfillment: table !== null ? 'table' : fulfillment, payment_method: paymentMethod || null, note,
        delivery_name: delivery.name, delivery_phone: delivery.phone, delivery_address: delivery.address,
        return_url: paymentMethod === 'online' ? returnUrl() : null,
      }));
      setStored(previous => [...previous, {id: result.id, token: result.token, at: Date.now()}]);
      setCart([]); setNote('');
      if (result.payment_url) { setMessage('Opening the payment page…'); window.location.assign(result.payment_url); return; }
      setMessage(`Order #${result.id} sent to the restaurant. Follow its progress above.`);
      document.querySelector('.my-orders')?.scrollIntoView({behavior: 'smooth'});
    } catch (e) { setMessage(e.message); }
    finally { pending.current = false; }
  }

  return <>
    <MyOrders slug={slug} stored={stored} setStored={setStored} reviewUrl={restaurant.google_review_url}/>
    {ordering && table === null && <section className="fulfillment">
      <p className="eyebrow">YOUR ORDER</p>
      <h2>How would you like your order?</h2>
      <div className="card fulfillment-options">
        <label><input type="radio" name="fulfillment" checked={fulfillment === 'eat_in'} onChange={() => setFulfillment('eat_in')}/> Eat in</label>
        <label><input type="radio" name="fulfillment" checked={fulfillment === 'takeaway'} onChange={() => setFulfillment('takeaway')}/> Takeaway</label>
        {restaurant.delivery_enabled && <label><input type="radio" name="fulfillment" checked={fulfillment === 'delivery'} onChange={() => setFulfillment('delivery')}/> Restaurant delivery</label>}
        {fulfillment === 'delivery' && <>
          <p>The restaurant will contact you about delivery.</p>
          <label>Name<input maxLength="120" autoComplete="name" value={delivery.name} onChange={e => setDelivery({...delivery, name: e.target.value})}/></label>
          <label>Phone<input type="tel" maxLength="60" autoComplete="tel" value={delivery.phone} onChange={e => setDelivery({...delivery, phone: e.target.value})}/></label>
          <label>Delivery address<textarea rows="3" maxLength="500" autoComplete="street-address" value={delivery.address} onChange={e => setDelivery({...delivery, address: e.target.value})}/></label>
        </>}
        {fulfillment === 'eat_in' && <p>Dining in? Scan your table QR code to attach your table number, or place your order without one.</p>}
      </div>
    </section>}
    <div className="guest-menu-head" id="guest-menu">
      <div><p className="eyebrow">MADE FOR SHARING</p><h2>Take a look at the menu.</h2>
        {addedRate > 0 && <p className="menu-tax-note">Prices are before {taxName}, which is added to your order.</p>}</div>
      <span className="table-pill">{typeLabel}</span>
    </div>
    {restaurant.menu.length > 6 && <div className="menu-tools">
      <input type="search" aria-label="Search the menu" placeholder="Search dishes" value={query} onChange={e => setQuery(e.target.value)}/>
      {!query && categories.length > 1 && <div className="category-chips" lang={lang || undefined}>{categories.map(c => <a key={c} href={`#cat-${encodeURIComponent(c)}`} className="table-pill">{t.category(c)}</a>)}</div>}
    </div>}
    <div className="menu-categories" lang={lang || undefined} dir={direction(lang)}>
      {restaurant.menu.length === 0 ? <div className="card"><p>The menu is being prepared.</p></div>
        : visible.length === 0 ? <div className="card"><p>No dishes match “{query}”.</p></div>
          : categories.map(category => <section className="menu-category" key={category} id={`cat-${encodeURIComponent(category)}`}>
            <h3>{t.category(category)}</h3>
            <div className="menu-list">{visible.filter(item => (item.category?.trim() || 'Other') === category).map(item => {
              const inCart = cart.filter(id => id === item.id).length;
              return <div className={`menu-item ${item.available ? '' : 'unavailable'}`} key={item.id}>
                {item.photo_url && <img className="guest-menu-photo" src={item.photo_url} alt="" loading="lazy"/>}
                <div className="menu-item-copy">
                  <h3>{t.name(item)}</h3>
                  {t.description(item) && <p>{t.description(item)}</p>}
                  {t.allergens(item) && <p className="allergens">Allergens: {t.allergens(item)}</p>}
                  <strong>{money(item.price, currency)}</strong>
                  {!item.available && <p>Currently unavailable</p>}
                </div>
                {ordering && <div className="quantity">
                  {inCart > 0 && <><button className="add-button" aria-label={`Remove one ${t.name(item)}`} onClick={() => removeOne(item.id)}>−</button><span aria-label={`${inCart} in order`}>{inCart}</span></>}
                  <button className="add-button" disabled={!item.available || cart.length >= 100} aria-label={`Add ${t.name(item)}`} onClick={() => add(item.id)}>+</button>
                </div>}
              </div>;
            })}</div>
          </section>)}
    </div>
    {table !== null && <section className="guest-service">
      <p className="eyebrow">AT YOUR TABLE</p>
      <h2>Need something?</h2>
      <div className="guest-actions">
        <button className="secondary" onClick={() => requestService('assistance')}>Request assistance</button>
        <button className="secondary" onClick={() => requestService('water')}>Request water</button>
        <button className="secondary" onClick={() => requestService('bill')}>Request the bill</button>
      </div>
      <p role="status">{serviceMessage}</p>
    </section>}
    {ordering && (restaurant.accept_cash || restaurant.accept_card || restaurant.online_payment) && <section className="payment-preference">
      <p className="eyebrow">PAYMENT</p>
      <h2>How will you pay?</h2>
      <div className="card fulfillment-options">
        {restaurant.accept_cash && <label><input type="radio" name="payment_method" checked={paymentMethod === 'cash'} onChange={() => setPaymentMethod('cash')}/> Cash in person</label>}
        {restaurant.accept_card && <label><input type="radio" name="payment_method" checked={paymentMethod === 'card'} onChange={() => setPaymentMethod('card')}/> Card in person</label>}
        {restaurant.online_payment && <label><input type="radio" name="payment_method" checked={paymentMethod === 'online'} onChange={() => setPaymentMethod('online')}/> Pay online now</label>}
        <p>{paymentMethod === 'online'
          ? 'You pay on a secure payment page by card, Apple Pay, Google Pay or a local method such as WeChat Pay or Alipay. The kitchen gets your order once it is paid.'
          : 'Pay the restaurant directly when you receive your order.'}</p>
      </div>
    </section>}
    {ordering && <div className={`card checkout${cart.length ? ' has-items' : ''}`}>
      <div className="checkout-summary">
        <strong>Your order</strong>
        <p>{cart.length} {cart.length === 1 ? 'item' : 'items'} · {money(total + tax, currency)}</p>
        {tax > 0 && <p>{money(total, currency)} + {taxName} {money(tax, currency)}</p>}
        <p role="status">{message}</p>
      </div>
      {cart.length > 0 && <div className="cart-items">
        {countItems(cart).map(({id, count}) => {
          const item = restaurant.menu.find(entry => entry.id === id);
          const name = item ? t.name(item) : '';
          return <div key={id}><span>{count} × {name}</span><span className="cart-buttons">
            <button type="button" className="text" onClick={() => removeOne(id)} aria-label={`Remove one ${name}`}>−</button>
            <button type="button" className="text" onClick={() => add(id)} aria-label={`Add one ${name}`}>+</button>
          </span></div>;
        })}
        <label className="order-note">Note for the kitchen <span className="optional">(optional)</span><input value={note} maxLength="300" onChange={e => setNote(e.target.value)} placeholder="e.g. no onions, allergy"/></label>
      </div>}
      <span className="table-pill">{typeLabel}</span>
      <button disabled={!cart.length} onClick={order}>Place order</button>
      <button className="text" disabled={!cart.length} onClick={() => setCart([])}>Clear</button>
    </div>}
    {!ordering && <p className="card">To order, please ask a member of staff.</p>}
  </>;
}
