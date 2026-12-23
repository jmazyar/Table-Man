import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {browserCountry, currencies, currencyFor, restaurantUrl} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {BankSettings} from './CheckoutSettings';
import MenuPaste from './MenuPaste';
import Addons from './Addons';

const STEPS = ['Your restaurant', 'What you need', 'Your menu', 'How guests pay'];

/** The kinds of place a restaurant can say it is (restaurant.rs, SHOP_KINDS): [id, name, hint]. */
export const SHOP_KINDS = [
  ['cafe', 'Café', 'Guests order and pay at the counter'],
  ['restaurant', 'Restaurant with tables', 'Guests sit down and order at the table'],
  ['takeaway', 'Takeaway and delivery', 'Food to take away or to deliver'],
  ['bar', 'Bar', 'Drinks and snacks at the bar or the table'],
];

/** What each kind of place usually offers its guests, turned on or off when the kind is first
 * chosen in the quick start. Add-ons not named here stay as they are, and everything can be
 * changed in the next step or later under Add-ons. */
const SUGGESTED = {
  cafe: {ordering_enabled: true, reservations_enabled: false, waitlist_enabled: false},
  restaurant: {ordering_enabled: true, reservations_enabled: true},
  takeaway: {ordering_enabled: true, delivery_enabled: true, reservations_enabled: false, waitlist_enabled: false},
  bar: {ordering_enabled: true, reservations_enabled: false},
};

/** The choice of kind, as large options. With `onChange` it is controlled (the quick start, which
 * hides the tables for takeaway); without, the form reads it (Settings). Nothing chosen sends
 * nothing, so the saved kind stays. */
export function ShopKind({value, onChange}) {
  return <fieldset className="shop-kinds">
    <legend>What kind of place is it?</legend>
    <div className="shop-kind-grid">
      {SHOP_KINDS.map(([id, name, hint]) => <label key={id} className="shop-kind">
        <input type="radio" name="shop_kind" value={id}
          {...(onChange ? {checked: value === id, onChange: () => onChange(id)} : {defaultChecked: value === id})}/>
        <span><strong>{name}</strong><small>{hint}</small></span>
      </label>)}
    </div>
  </fieldset>;
}

/** Step 1: name, country, currency, the kind of place and tables, the details everything else
 * depends on. `suggest` is false once the owner has seen the add-ons in this quick start, so
 * their own choices there are never undone. */
function Details({me, reload, next, suggest, suggested}) {
  const countries = useResource('/countries');
  const [country, setCountry] = useState(me.country_code || browserCountry());
  const [currency, setCurrency] = useState(me.country_code ? me.currency : currencyFor(me.country_code || browserCountry()) || me.currency);
  const [kind, setKind] = useState(me.shop_kind || '');
  const action = useAction();
  function pick(code) {
    setCountry(code);
    const own = currencyFor(code);
    if (own) setCurrency(own);
  }
  function save(event) {
    event.preventDefault();
    const fields = Object.fromEntries(new FormData(event.currentTarget));
    // Add-ons are suggested only when the kind is new: running the quick start again with the same
    // kind leaves them as the owner set them.
    const changed = kind && kind !== (me.shop_kind || '') && suggest;
    action.run(async () => {
      await api('/me', send('PUT', {name: fields.name, tables_count: Number(fields.tables_count), country_code: country, currency,
        ...(kind ? {shop_kind: kind} : {}), ...(changed ? SUGGESTED[kind] : {})}));
      if (changed) suggested(kind);
      await reload();
      next();
    });
  }
  return <form className="card settings" onSubmit={save}>
    <label>Restaurant name<input name="name" defaultValue={me.name} required maxLength="120"/></label>
    <label>Country<select value={country} onChange={e => pick(e.target.value)} required>
      <option value="">Choose your country</option>
      {(countries.data || []).map(c => <option key={c.code} value={c.code}>{c.name}</option>)}
    </select></label>
    <label>Currency<select value={currency} onChange={e => setCurrency(e.target.value)}>{currencies.map(c => <option key={c}>{c}</option>)}</select></label>
    <ShopKind value={kind} onChange={setKind}/>
    {/* A takeaway shop needs no table plan; the count stays as it is and can be set under Settings. */}
    {kind === 'takeaway'
      ? <input type="hidden" name="tables_count" value={me.tables_count || 1}/>
      : <label>Number of tables<input name="tables_count" type="number" min="1" max="500" defaultValue={me.tables_count} required/></label>}
    <button disabled={action.busy}>Save and continue</button>
    {action.message && <p role="alert">{action.message}</p>}
  </form>;
}

/** Step 2: what the restaurant offers its guests, as add-ons. Everything can change later. */
function Needs({me, reload, next, suggestedFor}) {
  const name = {cafe: 'café', restaurant: 'restaurant', takeaway: 'takeaway shop', bar: 'bar'}[suggestedFor];
  return <div className="card settings">
    {name && <p><strong>We switched on what a {name} usually needs.</strong> Change anything you like.</p>}
    <p>Turn on what you want to offer. You can change this at any time under More → Add-ons, where you also find the checkout screen, payment services and more.</p>
    <Addons me={me} reload={reload} only={['guests']} embedded/>
    <div className="quick-start-actions"><button type="button" onClick={next}>Continue</button></div>
  </div>;
}

/** Step 3: the whole menu as text. */
function Dishes({me, next}) {
  const menu = useResource('/menu');
  const count = menu.data?.length || 0;
  return <div className="card settings">
    {count > 0 && <p><strong>Your menu has {count} {count === 1 ? 'dish' : 'dishes'}.</strong> Add more here, or continue.</p>}
    <MenuPaste currency={me.currency} onAdded={() => menu.reload()}/>
    <div className="quick-start-actions">
      <button type="button" className={count ? '' : 'secondary'} onClick={next}>{count ? 'Continue' : 'Skip for now'}</button>
    </div>
  </div>;
}

/** Step 4: what guests can pay with, and a bank transfer code if the restaurant wants one. */
function Paying({me, reload, next}) {
  const checkout = useResource('/checkout');
  const action = useAction();
  function save(event) {
    event.preventDefault();
    const fields = new FormData(event.currentTarget);
    action.run(async () => {
      await api('/me', send('PUT', {name: me.name, tables_count: me.tables_count, accept_cash: fields.get('accept_cash') === 'on', accept_card: fields.get('accept_card') === 'on'}));
      await reload();
      next();
    });
  }
  return <>
    <form className="card settings" onSubmit={save}>
      <h3>At the table or the counter</h3>
      <label className="delivery-toggle"><input name="accept_cash" type="checkbox" defaultChecked={me.accept_cash}/> Cash</label>
      <label className="delivery-toggle"><input name="accept_card" type="checkbox" defaultChecked={me.accept_card}/> Card, on your own card terminal</label>
      <p>Guests see these when they order. You mark each bill paid in TableMan.</p>
      <button disabled={action.busy}>Save and finish</button>
      {action.message && <p role="alert">{action.message}</p>}
    </form>
    {checkout.data && <BankSettings data={checkout.data} setData={checkout.setData}/>}
    <div className="card settings">
      <h3>Card readers and paying online</h3>
      <p>Card readers linked to TableMan, and paying online when guests order, need an account with a payment provider such as Stripe, Mollie, PayPal or SumUp.
        {me.role === 'owner' ? <> Connect one later under <a href="#payments">More → Payments</a>; it takes a few minutes with the provider&apos;s key.</> : ' The owner can connect one under More → Payments.'}</p>
    </div>
  </>;
}

/** Ready: the last two essential steps, printing the codes and trying an order. */
function Ready({me}) {
  // A takeaway shop's guests order from one code at the counter, in the window or on a flyer.
  const takeaway = me.shop_kind === 'takeaway';
  return <div className="card settings">
    <h3>You are ready for your first guests</h3>
    <ol className="quick-start-next">
      {takeaway
        ? <li><a href="#tables">Print your QR code</a> and put it at the counter, in the window or on your flyers.</li>
        : <li><a href="#tables">Print the table QR codes</a> and put one on each table.</li>}
      {takeaway
        ? <li><a href={restaurantUrl(me.slug)} target="_blank" rel="noreferrer">Place a test order</a> as a guest, then watch it arrive under <a href="#orders">Orders</a>.</li>
        : <li><a href={restaurantUrl(me.slug, 1)} target="_blank" rel="noreferrer">Place a test order</a> as a guest at table 1, then watch it arrive under <a href="#kitchen">Kitchen</a>.</li>}
    </ol>
    <p>Opening hours, your guest page&apos;s design, a team and backups are in the checklist under <a href="#manage">More</a>, whenever you have time.</p>
    <a className="button-link" href="#home">Go to the dashboard</a>
  </div>;
}

/** The quick start: a new restaurant's details, what it offers, its menu and payments, one step after the other. */
export default function QuickStart({me, reload}) {
  const [step, setStep] = useState(0);
  // Whether the owner has seen the add-ons step, and the kind they were last suggested for.
  const [sawNeeds, setSawNeeds] = useState(false);
  const [suggestedFor, setSuggestedFor] = useState('');
  const go = i => { if (i === 1) setSawNeeds(true); setStep(i); };
  const next = () => { go(step + 1); window.scrollTo(0, 0); };
  return <section className="quick-start">
    <p className="eyebrow">QUICK START</p>
    <h2>{step < STEPS.length ? STEPS[step] : 'Done'}</h2>
    <ol className="quick-start-steps" aria-label="Steps">
      {STEPS.map((label, i) => <li key={label} className={i < step ? 'done' : i === step ? 'current' : ''} aria-current={i === step ? 'step' : undefined}>
        <button type="button" className="text" onClick={() => go(i)}>{i + 1}. {label}</button>
      </li>)}
    </ol>
    {step === 0 && <Details me={me} reload={reload} next={next} suggest={!sawNeeds} suggested={setSuggestedFor}/>}
    {step === 1 && <Needs me={me} reload={reload} next={next} suggestedFor={suggestedFor}/>}
    {step === 2 && <Dishes me={me} next={next}/>}
    {step === 3 && <Paying me={me} reload={reload} next={next}/>}
    {step === 4 && <Ready me={me}/>}
  </section>;
}
