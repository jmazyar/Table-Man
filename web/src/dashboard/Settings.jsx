import React, {useEffect, useState} from 'react';
import {api, send} from '../lib/api';
import {currencies} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import BookingCalendar from './BookingCalendar';
import EmailSettings from './EmailSettings';
import ReservationSettings from './ReservationSettings';

export default function Settings({me, reload}) {
  return <section>
    <p className="eyebrow">YOUR RESTAURANT</p><h2>Settings</h2>
    <div className="settings-columns">
      <RestaurantSettings me={me} reload={reload}/>
      <div className="settings-stack">
        <ReservationSettings key={me.tables_count}/>
        <BookingCalendar/>
        {me.installation_owner && <EmailSettings me={me}/>}
      </div>
    </div>
  </section>;
}

function RestaurantSettings({me, reload}) {
  const countries = useResource('/provider-countries');
  const [country, setCountry] = useState(me.country_code || '');
  const [providers, setProviders] = useState(null);
  const [selected, setSelected] = useState([]);
  const [providerError, setProviderError] = useState('');
  const {busy, message, run} = useAction();
  const listed = (countries.data || []).some(c => c.code === country);

  useEffect(() => {
    if (!countries.data) return;
    if (!listed) { setProviders([]); setSelected([]); setProviderError(''); return; }
    let cancelled = false;
    setProviders(null); setProviderError('');
    api(`/providers?country=${encodeURIComponent(country)}`)
      .then(result => { if (!cancelled) { setProviders(result.providers); setSelected(result.selected); } })
      .catch(error => { if (!cancelled) setProviderError(error.message); });
    return () => { cancelled = true; };
  }, [country, countries.data]);

  const toggle = id => setSelected(previous => previous.includes(id) ? previous.filter(value => value !== id) : [...previous, id]);
  const otherCountry = me.country_code && countries.data && !countries.data.some(c => c.code === me.country_code) ? me.country_code : '';

  function submit(event) {
    event.preventDefault();
    const d = Object.fromEntries(new FormData(event.currentTarget));
    d.tables_count = Number(d.tables_count);
    d.delivery_enabled = d.delivery_enabled === 'on';
    d.accept_cash = d.accept_cash === 'on';
    d.accept_card = d.accept_card === 'on';
    d.ordering_enabled = d.ordering_enabled === 'on';
    d.reservations_enabled = d.reservations_enabled === 'on';
    d.waitlist_enabled = d.waitlist_enabled === 'on';
    d.tips_enabled = d.tips_enabled === 'on';
    d.tax_added = d.tax_added === 'added';
    d.tax_rate = Math.round(Number(String(d.tax_rate || '0').replace(',', '.')) * 100);
    if (listed) d.selected_providers = selected;
    run(async () => { await api('/me', send('PUT', d)); await reload(); }, 'Settings saved.');
  }

  return <form className="card settings" onSubmit={submit}>
    <h3>Restaurant</h3>
    <label>Restaurant name<input name="name" defaultValue={me.name} required maxLength="120"/></label>
    <label>Number of tables<input name="tables_count" type="number" min="1" max="500" defaultValue={me.tables_count} required/></label>
    <label>Country<select name="country_code" value={country} onChange={e => setCountry(e.target.value)}>
      <option value={otherCountry}>Other</option>
      {(countries.data || []).map(c => <option key={c.code} value={c.code}>{c.name}</option>)}
    </select></label>
    <label>Currency<select name="currency" defaultValue={me.currency}>{currencies.map(c => <option key={c}>{c}</option>)}</select></label>
    <p>Changing currency keeps menu prices as entered. Previous orders retain their original currency.</p>
    <fieldset className="payment-settings">
      <legend>Payment methods accepted at the restaurant or on delivery</legend>
      <label className="delivery-toggle"><input name="accept_cash" type="checkbox" defaultChecked={me.accept_cash}/> Cash</label>
      <label className="delivery-toggle"><input name="accept_card" type="checkbox" defaultChecked={me.accept_card}/> Card in person</label>
      <p>Guests pay the restaurant directly. Staff record payment on the Tables or Orders tab.</p>
    </fieldset>
    <fieldset className="payment-settings">
      <legend>What guests can do on your guest page</legend>
      <label className="delivery-toggle"><input name="ordering_enabled" type="checkbox" defaultChecked={me.ordering_enabled}/> Order food from their phone</label>
      <label className="delivery-toggle"><input name="reservations_enabled" type="checkbox" defaultChecked={me.reservations_enabled}/> Book a table online</label>
      <label className="delivery-toggle"><input name="delivery_enabled" type="checkbox" defaultChecked={me.delivery_enabled}/> Order restaurant-managed delivery</label>
      <label className="delivery-toggle"><input name="waitlist_enabled" type="checkbox" defaultChecked={me.waitlist_enabled}/> Join a waitlist when all tables are taken, from a QR code at the door</label>
      <p>Switch off what you don't use. Guests still see your menu, and staff can still take orders and phone bookings.</p>
    </fieldset>
    <fieldset className="payment-settings">
      <legend>Tax and tips</legend>
      <div className="form-row">
        <label>Tax rate (%)<input name="tax_rate" inputMode="decimal" defaultValue={me.tax_rate ? me.tax_rate / 100 : ''} placeholder="0, or e.g. 19"/></label>
        <label>Name on receipts<input name="tax_label" maxLength="20" defaultValue={me.tax_label || ''} placeholder="VAT, GST, Tax"/></label>
      </div>
      <label>How tax is charged<select name="tax_added" defaultValue={me.tax_added ? 'added' : 'included'}>
        <option value="included">Included in menu prices (VAT, GST)</option>
        <option value="added">Added on top at checkout (sales tax)</option>
      </select></label>
      <small>Included: menu prices are what guests pay, and receipts show how much of that is tax. Added: guests see menu prices before tax,
        and the tax is added to their order, bill and receipt. Leave the rate empty if you do not charge tax.</small>
      <label className="delivery-toggle"><input name="tips_enabled" type="checkbox" defaultChecked={me.tips_enabled}/> Offer tips on the checkout screen (5, 10 or 15 %)</label>
    </fieldset>
    <details className="provider-details">
    <summary>Payment and delivery services (optional)</summary>
    <fieldset className="payment-settings provider-settings">
      <legend>Payment and delivery services</legend>
      <p>Record the providers your restaurant works with. They are saved as preferences; TableMan does not send orders or payments to them.</p>
      {providerError && <p role="alert">{providerError}</p>}
      {providers === null && !providerError && <p role="status">Loading services…</p>}
      {providers && !listed && <p>No providers are listed for other countries yet.</p>}
      {providers && ['payment', 'delivery'].map(type => {
        const group = providers.filter(provider => provider.type === type);
        return group.length > 0 && <div key={type}>
          <h3>{type === 'payment' ? 'Payment services' : 'Delivery services'}</h3>
          {group.map(provider => <div className="provider-option" key={provider.id}>
            <label className="delivery-toggle"><input type="checkbox" checked={selected.includes(provider.id)} onChange={() => toggle(provider.id)}/>{provider.name}</label>
            <span>Not connected</span>
            <a href={provider.website} target="_blank" rel="noopener noreferrer">Provider details</a>
          </div>)}
        </div>;
      })}
      <small>Provider eligibility and local delivery coverage depend on the provider and your location.</small>
    </fieldset>
    </details>
    <fieldset className="payment-settings">
      <legend>Details for Google</legend>
      <p>Shown on your guest page and read by Google and other search engines. <a href="#google">More → Google</a> shows how to connect your Google profile.</p>
      <label>Address <span className="optional">(optional)</span><input name="address" maxLength="300" defaultValue={me.address || ''} placeholder="12 Market Street, 10115 Berlin" autoComplete="street-address"/></label>
      <label>Phone <span className="optional">(optional)</span><input name="phone" type="tel" maxLength="40" defaultValue={me.phone || ''} autoComplete="tel"/></label>
      <label>Kind of food <span className="optional">(optional)</span><input name="cuisine" maxLength="80" defaultValue={me.cuisine || ''} placeholder="Italian, pizza"/></label>
      <label>Google review link <span className="optional">(optional)</span><input name="google_review_url" type="url" maxLength="2048" defaultValue={me.google_review_url || ''} placeholder="https://g.page/..."/></label>
      <small>With a review link, guests see a review button on your guest page and are asked for a review after paying.</small>
      <label>Google Search Console tag <span className="optional">(optional)</span><input name="google_verification" maxLength="300" defaultValue={me.google_verification || ''} placeholder='<meta name="google-site-verification" content="…">' autoComplete="off"/></label>
      <small>Paste the HTML tag Google Search Console gives you; TableMan puts it on your guest page so Google can confirm the page is yours.</small>
    </fieldset>
    <p role="status">{message}</p>
    <button disabled={busy || providers === null}>Save settings</button>
  </form>;
}
