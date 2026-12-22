import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {browserCountry, currencies, currencyFor, restaurantUrl} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {BankSettings} from './CheckoutSettings';
import MenuPaste from './MenuPaste';
import Addons from './Addons';

const STEPS = ['Your restaurant', 'What you need', 'Your menu', 'How guests pay'];

/** Step 1: name, country, currency and tables, the details everything else depends on. */
function Details({me, reload, next}) {
  const countries = useResource('/countries');
  const [country, setCountry] = useState(me.country_code || browserCountry());
  const [currency, setCurrency] = useState(me.country_code ? me.currency : currencyFor(me.country_code || browserCountry()) || me.currency);
  const action = useAction();
  function pick(code) {
    setCountry(code);
    const own = currencyFor(code);
    if (own) setCurrency(own);
  }
  function save(event) {
    event.preventDefault();
    const fields = Object.fromEntries(new FormData(event.currentTarget));
    action.run(async () => {
      await api('/me', send('PUT', {name: fields.name, tables_count: Number(fields.tables_count), country_code: country, currency}));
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
    <label>Number of tables<input name="tables_count" type="number" min="1" max="500" defaultValue={me.tables_count} required/></label>
    <button disabled={action.busy}>Save and continue</button>
    {action.message && <p role="alert">{action.message}</p>}
  </form>;
}

/** Step 2: what the restaurant offers its guests, as add-ons. Everything can change later. */
function Needs({me, reload, next}) {
  return <div className="card settings">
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
  return <div className="card settings">
    <h3>You are ready for your first guests</h3>
    <ol className="quick-start-next">
      <li><a href="#tables">Print the table QR codes</a> and put one on each table.</li>
      <li><a href={restaurantUrl(me.slug, 1)} target="_blank" rel="noreferrer">Place a test order</a> as a guest at table 1, then watch it arrive under <a href="#kitchen">Kitchen</a>.</li>
    </ol>
    <p>Opening hours, your guest page&apos;s design, a team and backups are in the checklist under <a href="#manage">More</a>, whenever you have time.</p>
    <a className="button-link" href="#floor">Go to the dashboard</a>
  </div>;
}

/** The quick start: a new restaurant's details, what it offers, its menu and payments, one step after the other. */
export default function QuickStart({me, reload}) {
  const [step, setStep] = useState(0);
  const next = () => { setStep(step + 1); window.scrollTo(0, 0); };
  return <section className="quick-start">
    <p className="eyebrow">QUICK START</p>
    <h2>{step < STEPS.length ? STEPS[step] : 'Done'}</h2>
    <ol className="quick-start-steps" aria-label="Steps">
      {STEPS.map((label, i) => <li key={label} className={i < step ? 'done' : i === step ? 'current' : ''} aria-current={i === step ? 'step' : undefined}>
        <button type="button" className="text" onClick={() => setStep(i)}>{i + 1}. {label}</button>
      </li>)}
    </ol>
    {step === 0 && <Details me={me} reload={reload} next={next}/>}
    {step === 1 && <Needs me={me} reload={reload} next={next}/>}
    {step === 2 && <Dishes me={me} next={next}/>}
    {step === 3 && <Paying me={me} reload={reload} next={next}/>}
    {step === 4 && <Ready me={me}/>}
  </section>;
}
