import React from 'react';
import {api, send} from '../lib/api';
import {currencies} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import BookingCalendar from './BookingCalendar';
import EmailSettings from './EmailSettings';
import ReservationSettings from './ReservationSettings';
import {ShopKind} from './QuickStart';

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
  const countries = useResource('/countries');
  const {busy, message, run} = useAction();

  function submit(event) {
    event.preventDefault();
    const d = Object.fromEntries(new FormData(event.currentTarget));
    d.tables_count = Number(d.tables_count);
    d.accept_cash = d.accept_cash === 'on';
    d.accept_card = d.accept_card === 'on';
    d.tax_added = d.tax_added === 'added';
    d.tax_rate = Math.round(Number(String(d.tax_rate || '0').replace(',', '.')) * 100);
    run(async () => { await api('/me', send('PUT', d)); await reload(); }, 'Settings saved.');
  }

  return <form className="card settings" onSubmit={submit}>
    <h3>Restaurant</h3>
    <label>Restaurant name<input name="name" defaultValue={me.name} required maxLength="120"/></label>
    <label>Number of tables<input name="tables_count" type="number" min="1" max="500" defaultValue={me.tables_count} required/></label>
    <ShopKind value={me.shop_kind || ''}/>
    <small>The start page puts the screens you use most first. Add-ons stay as you set them.</small>
    <label>Country<select name="country_code" defaultValue={me.country_code || ''} key={countries.data ? 'loaded' : 'loading'}>
      <option value="">Choose your country</option>
      {(countries.data || []).map(c => <option key={c.code} value={c.code}>{c.name}</option>)}
    </select></label>
    <small>The country decides which payment and delivery services <a href="#addons">Add-ons</a> offers.</small>
    <label>Currency<select name="currency" defaultValue={me.currency}>{currencies.map(c => <option key={c}>{c}</option>)}</select></label>
    <p>Changing currency keeps menu prices as entered. Previous orders retain their original currency.</p>
    <fieldset className="payment-settings">
      <legend>Payment methods accepted at the restaurant or on delivery</legend>
      <label className="delivery-toggle"><input name="accept_cash" type="checkbox" defaultChecked={me.accept_cash}/> Cash</label>
      <label className="delivery-toggle"><input name="accept_card" type="checkbox" defaultChecked={me.accept_card}/> Card in person</label>
      <p>Guests pay the restaurant directly. Staff record payment on the Tables or Orders tab.</p>
    </fieldset>
    <p className="qr-notice">Ordering from phones, online bookings, delivery, the waitlist, tips and payment services are switched on and off under <a href="#addons">More → Add-ons</a>.</p>
    <fieldset className="payment-settings">
      <legend>Tax</legend>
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
    </fieldset>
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
    <button disabled={busy}>Save settings</button>
  </form>;
}
