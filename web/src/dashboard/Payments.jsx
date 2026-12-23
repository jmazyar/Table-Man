import React from 'react';
import {providerNames} from '../lib/format';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';
import '../styles/design.css';

const link = (href, text) => <a href={href} target="_blank" rel="noreferrer">{text}</a>;

/** Regional providers that only need their keys: how to get them, and the fields to fill in. */
const REGIONAL = {
  razorpay: {
    about: 'Online payment in India: UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets, in rupees.',
    steps: [<>Create a Razorpay account at {link('https://dashboard.razorpay.com/signup', 'razorpay.com')}, or sign in.</>,
      <>Under <strong>Account &amp; Settings → API Keys</strong>, generate a key. Start in <strong>Test mode</strong> (rzp_test_…).</>,
      <>Copy the <strong>key ID</strong> and the <strong>key secret</strong>.</>],
    fields: [['client_id', 'Key ID', 'rzp_live_… or rzp_test_…', false], ['secret_key', 'Key secret', '', true]],
  },
  mercadopago: {
    about: 'Online payment in Latin America (Brazil, Mexico, Argentina, Colombia, Peru): cards, Pix, Mercado Pago accounts and local methods.',
    steps: [<>Sign in at {link('https://www.mercadopago.com/developers/panel/app', 'Mercado Pago Developers')} and create an application for <strong>Checkout Pro</strong>.</>,
      <>Under <strong>Credentials</strong>, copy the <strong>access token</strong>. Test credentials start with TEST-, production ones with APP_USR-.</>],
    fields: [['secret_key', 'Access token', 'APP_USR-… or TEST-…', true]],
  },
  paystack: {
    about: 'Online payment in Nigeria, Ghana, South Africa and Kenya: cards, bank transfers, USSD and mobile money.',
    steps: [<>Create a Paystack account at {link('https://dashboard.paystack.com/#/signup', 'paystack.com')}, or sign in.</>,
      <>Under <strong>Settings → API Keys &amp; Webhooks</strong>, copy the <strong>secret key</strong>. Start with the test key (sk_test_…).</>,
      <>Paystack emails its receipts for these payments to the restaurant's email address.</>],
    fields: [['secret_key', 'Secret key', 'sk_live_… or sk_test_…', true]],
  },
};

/** The restaurant's own payment accounts: online payment (Stripe, Mollie or PayPal), and card readers (Stripe, SumUp). */
export default function Payments() {
  const {data, error, setData} = useResource('/payments');
  const readers = useResource('/terminals');
  const stripe = data?.providers.find(p => p.provider === 'stripe');
  const sumup = data?.providers.find(p => p.provider === 'sumup');
  const mollie = data?.providers.find(p => p.provider === 'mollie');
  const paypal = data?.providers.find(p => p.provider === 'paypal');
  const withReaders = data?.providers.filter(p => p.connected && ['stripe', 'sumup'].includes(p.provider)) || [];
  const online = data?.providers.find(p => p.online_enabled);

  return <section>
    <p className="eyebrow">PAYMENTS</p><h2>Payments</h2>
    <p>Connect your own payment account. The money goes straight to it; TableMan never sees card details.
      Guests pay online with one account at a time{online ? <>: now <strong>{providerNames[online.provider]}</strong></> : ''}. The checkout screen (More → Checkout screen) uses all of them.</p>
    <p className="qr-notice">
      <strong>What it costs.</strong> TableMan takes nothing, but each provider charges a fee on every payment, usually a percentage plus a fixed amount, and some have monthly plans. Card readers are bought or rented from the provider and need Wi-Fi or mobile data. Check the provider's current prices before you connect it. Cash and the bank transfer codes under More → Checkout screen need no provider, so there is no provider fee; your bank's usual charges may apply.
    </p>
    {error && <p role="alert">{error}</p>}
    {!data && !error && <p role="status">Loading…</p>}
    {stripe && <Stripe account={stripe} setData={setData} reloadReaders={readers.reload}/>}
    {mollie && <Mollie account={mollie} setData={setData}/>}
    {paypal && <PayPal account={paypal} setData={setData}/>}
    {Object.keys(REGIONAL).map(id => {
      const account = data?.providers.find(p => p.provider === id);
      return account && <Regional key={id} account={account} setData={setData}/>;
    })}
    {sumup && <SumUp account={sumup} setData={setData} reloadReaders={readers.reload}/>}
    {withReaders.length > 0 && <Readers readers={readers} connected={withReaders}/>}
  </section>;
}

/** What a provider costs, in one line before its setup, so nobody connects one by surprise. */
function Cost({children}) {
  return <p className="cost-line"><span className="cost-tag paid">Provider fees</span> {children}</p>;
}

function Disconnect({provider, name, setData, reloadReaders, action}) {
  async function disconnect() {
    const what = {stripe: 'Online payment and its card readers stop', sumup: 'Its card readers stop'}[provider] || 'Online payment with it stops';
    if (!await ask(`Disconnect ${name}? ${what} working in TableMan. Payments already made stay in your ${name} account.`, {action: 'Disconnect', danger: true})) return;
    action.run(async () => {
      await api(`/payments/${provider}`, send('DELETE'));
      setData(await api('/payments'));
      reloadReaders?.();
    }, `${name} is disconnected.`);
  }
  return <button type="button" className="delete-button" onClick={disconnect} disabled={action.busy}>Disconnect</button>;
}

function Stripe({account, setData, reloadReaders}) {
  const action = useAction();
  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {secret_key} = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api('/payments/stripe', send('PUT', {secret_key, online_enabled: true})));
      form.reset();
      reloadReaders();
    }, 'Stripe is connected. Guests can now choose "Pay online now" when they order.');
  }
  return <div className="card settings">
    <h3>Stripe</h3>
    <p>Online payment when guests order: card, Apple Pay, Google Pay, and local methods such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna. Also Stripe's card readers (Stripe Reader S700, BBPOS WisePOS E) at the table.</p>
    <Cost>Stripe takes a fee on each payment. Card readers are optional and bought from Stripe.</Cost>
    {account.connected ? <>
      <Connected account={account}/>
      <OnlineSwitch account={account} setData={setData} action={action}/>
      <p role="status">{action.message}</p>
      <Disconnect provider="stripe" name="Stripe" setData={setData} reloadReaders={reloadReaders} action={action}/>
    </> : <form onSubmit={connect}>
      <ol>
        <li>Create a Stripe account at {link('https://dashboard.stripe.com/register', 'stripe.com')}, or sign in.</li>
        <li>In {link('https://dashboard.stripe.com/settings/payment_methods', 'Payment methods')}, turn on the methods your guests use, such as WeChat Pay or Alipay.</li>
        <li>Under {link('https://dashboard.stripe.com/apikeys', 'Developers → API keys')}, copy the secret key. Start with a test key (sk_test_…) and try an order with card 4242 4242 4242 4242.</li>
      </ol>
      <label>Secret key<input name="secret_key" type="password" required autoComplete="off" placeholder="sk_live_… or sk_test_…"/></label>
      <p role="alert">{action.message}</p>
      <button disabled={action.busy}>{action.busy ? 'Checking…' : 'Connect Stripe'}</button>
    </form>}
  </div>;
}

/** The switch for online payment with one provider; turning it on turns the others off. */
function OnlineSwitch({account, setData, action}) {
  const name = providerNames[account.provider];
  function setOnline(online_enabled) {
    action.run(async () => setData(await api(`/payments/${account.provider}`, send('PUT', {online_enabled}))),
      online_enabled ? `Guests now pay online with ${name}.` : 'Online payment is off. Guests pay in person.');
  }
  return <label className="delivery-toggle"><input type="checkbox" checked={account.online_enabled} disabled={action.busy}
    onChange={event => setOnline(event.target.checked)}/> Guests pay online with {name} when they order</label>;
}

function Connected({account, children}) {
  return <p><strong>Connected{account.account_name ? ` to ${account.account_name}` : ''}</strong>
    {children} · key {account.key_hint}{account.test_mode ? ' · test mode (no real money)' : ''}</p>;
}

function Mollie({account, setData}) {
  const action = useAction();
  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {secret_key} = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api('/payments/mollie', send('PUT', {secret_key, online_enabled: true})));
      form.reset();
    }, 'Mollie is connected. Guests can now choose "Pay online now" when they order.');
  }
  return <div className="card settings">
    <h3>Mollie</h3>
    <p>Online payment, popular in Europe: cards, Apple Pay, iDEAL, Bancontact, TWINT, Klarna, EPS, PayPal and more, as turned on in your Mollie dashboard.</p>
    <Cost>Mollie takes a fee on each payment, different for each payment method.</Cost>
    {account.connected ? <>
      <Connected account={account}/>
      <OnlineSwitch account={account} setData={setData} action={action}/>
      <p role="status">{action.message}</p>
      <Disconnect provider="mollie" name="Mollie" setData={setData} action={action}/>
    </> : <form onSubmit={connect}>
      <ol>
        <li>Create a Mollie account at {link('https://my.mollie.com/dashboard/signup', 'mollie.com')}, or sign in.</li>
        <li>Under <strong>Settings → Payment methods</strong>, turn on the methods your guests use.</li>
        <li>Under <strong>Developers → API keys</strong>, copy the API key. Start with the test key (test_…).</li>
      </ol>
      <label>API key<input name="secret_key" type="password" required autoComplete="off" placeholder="live_… or test_…"/></label>
      <p role="alert">{action.message}</p>
      <button disabled={action.busy}>{action.busy ? 'Checking…' : 'Connect Mollie'}</button>
    </form>}
  </div>;
}

function PayPal({account, setData}) {
  const action = useAction();
  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {client_id, secret_key} = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api('/payments/paypal', send('PUT', {client_id, secret_key, online_enabled: true})));
      form.reset();
    }, 'PayPal is connected. Guests can now choose "Pay online now" when they order.');
  }
  return <div className="card settings">
    <h3>PayPal</h3>
    <p>Online payment with a PayPal account, or a card on PayPal's page, in most countries.</p>
    <Cost>PayPal takes a fee on each payment.</Cost>
    {account.connected ? <>
      <Connected account={account}> · app {account.merchant_code}</Connected>
      <OnlineSwitch account={account} setData={setData} action={action}/>
      <p role="status">{action.message}</p>
      <Disconnect provider="paypal" name="PayPal" setData={setData} action={action}/>
    </> : <form onSubmit={connect}>
      <ol>
        <li>Sign in with your PayPal business account at {link('https://developer.paypal.com/dashboard/applications', 'developer.paypal.com')}.</li>
        <li>Under <strong>Apps &amp; Credentials</strong>, create an app (choose <strong>Sandbox</strong> to test, <strong>Live</strong> for real payments).</li>
        <li>Copy its <strong>client ID</strong> and <strong>secret</strong>. TableMan finds out whether they are for the sandbox.</li>
      </ol>
      <label>Client ID<input name="client_id" required autoComplete="off"/></label>
      <label>Secret<input name="secret_key" type="password" required autoComplete="off"/></label>
      <p role="alert">{action.message}</p>
      <button disabled={action.busy}>{action.busy ? 'Checking…' : 'Connect PayPal'}</button>
    </form>}
  </div>;
}

function Regional({account, setData}) {
  const action = useAction();
  const name = providerNames[account.provider];
  const {about, steps, fields} = REGIONAL[account.provider];
  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api(`/payments/${account.provider}`, send('PUT', {...values, online_enabled: true})));
      form.reset();
    }, `${name} is connected. Guests can now choose "Pay online now" when they order.`);
  }
  return <div className="card settings">
    <h3>{name}</h3>
    <p>{about}</p>
    <Cost>{name} takes a fee on each payment.</Cost>
    {account.connected ? <>
      <Connected account={account}>{account.merchant_code ? ` · key ID ${account.merchant_code}` : ''}</Connected>
      <OnlineSwitch account={account} setData={setData} action={action}/>
      <p role="status">{action.message}</p>
      <Disconnect provider={account.provider} name={name} setData={setData} action={action}/>
    </> : <form onSubmit={connect}>
      <ol>{steps.map((step, i) => <li key={i}>{step}</li>)}</ol>
      {fields.map(([field, label, placeholder, secret]) => <label key={field}>{label}
        <input name={field} type={secret ? 'password' : 'text'} required autoComplete="off" placeholder={placeholder}/></label>)}
      <p role="alert">{action.message}</p>
      <button disabled={action.busy}>{action.busy ? 'Checking…' : `Connect ${name}`}</button>
    </form>}
  </div>;
}

function SumUp({account, setData, reloadReaders}) {
  const action = useAction();
  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {secret_key, merchant_code} = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api('/payments/sumup', send('PUT', {secret_key, merchant_code})));
      form.reset();
      reloadReaders();
    }, 'SumUp is connected. Pair your SumUp Solo below.');
  }
  return <div className="card settings">
    <h3>SumUp</h3>
    <p>SumUp Solo card readers at the table. Staff charge the bill from TableMan; the guest pays on the reader.</p>
    <Cost>Needs a SumUp card reader, bought from SumUp. SumUp takes a fee on each card payment.</Cost>
    {account.connected ? <>
      <p><strong>Connected</strong> · merchant {account.merchant_code} · key {account.key_hint}</p>
      <p role="status">{action.message}</p>
      <Disconnect provider="sumup" name="SumUp" setData={setData} reloadReaders={reloadReaders} action={action}/>
    </> : <form onSubmit={connect}>
      <ol>
        <li>Sign in to your SumUp account at {link('https://me.sumup.com', 'me.sumup.com')}.</li>
        <li>Under <strong>Settings → For developers → API keys</strong>, create a key and copy it (sup_sk_…).</li>
        <li>Copy your <strong>merchant code</strong> from your SumUp profile, such as MC0X0ABC.</li>
      </ol>
      <label>API key<input name="secret_key" type="password" required autoComplete="off" placeholder="sup_sk_…"/></label>
      <label>Merchant code<input name="merchant_code" required autoComplete="off" placeholder="MC0X0ABC"/></label>
      <p role="alert">{action.message}</p>
      <button disabled={action.busy}>{action.busy ? 'Checking…' : 'Connect SumUp'}</button>
    </form>}
  </div>;
}

function Readers({readers, connected}) {
  const action = useAction();
  const list = readers.data?.readers || [];
  function pair(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const body = Object.fromEntries(new FormData(form));
    action.run(async () => {
      readers.setData(await api('/terminals/pair', send('POST', body)));
      form.reset();
    }, 'Reader paired. Staff now see "Charge on …" under a table\'s open bill.');
  }
  return <div className="card settings">
    <h3>Card readers</h3>
    <p>Staff charge a table's bill or an order on a reader; it is marked paid by card once the guest has paid.</p>
    {readers.error && <p role="alert">{readers.error}</p>}
    {readers.data?.problems.map(problem => <p role="alert" key={problem}>{problem}</p>)}
    {!readers.data ? <p role="status">Looking for readers…</p> : list.length
      ? <ul>{list.map(r => <li key={r.id}><strong>{r.label}</strong> · {providerNames[r.provider]}
        {r.online === true ? ' · online' : r.online === false ? ' · offline' : ''}{r.simulated ? ' · simulated' : ''}</li>)}</ul>
      : <p>No readers yet.</p>}
    <form onSubmit={pair}>
      <h3>Pair a reader</h3>
      <p><strong>SumUp Solo:</strong> on the reader, open Connections → API → Connect and enter the code it shows. <strong>Stripe:</strong> enter the registration code the reader shows (Stripe needs a location under Terminal → Locations first); in test mode, <code>simulated-wpe</code> adds a simulated reader.</p>
      <label>Account<select name="provider" defaultValue={connected[0].provider}>
        {connected.map(p => <option key={p.provider} value={p.provider}>{providerNames[p.provider]}</option>)}
      </select></label>
      <label>Code<input name="code" required autoComplete="off"/></label>
      <label>Name<input name="label" placeholder="Counter" maxLength={60}/></label>
      <p role="status">{action.message}</p>
      <button className="secondary" disabled={action.busy}>{action.busy ? 'Pairing…' : 'Pair reader'}</button>
    </form>
  </div>;
}
