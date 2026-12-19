import React from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';

const link = (href, text) => <a href={href} target="_blank" rel="noreferrer">{text}</a>;

/** The restaurant's own Stripe and SumUp accounts: online payment, and card readers at the table. */
export default function Payments() {
  const {data, error, setData} = useResource('/payments');
  const readers = useResource('/terminals');
  const stripe = data?.providers.find(p => p.provider === 'stripe');
  const sumup = data?.providers.find(p => p.provider === 'sumup');
  const connected = data?.providers.filter(p => p.connected) || [];

  return <section>
    <p className="eyebrow">PAYMENTS</p><h2>Payments</h2>
    <p>Connect your own payment account. The money goes straight to it; TableMan never sees card details.</p>
    {error && <p role="alert">{error}</p>}
    {!data && !error && <p role="status">Loading…</p>}
    {stripe && <Stripe account={stripe} setData={setData} reloadReaders={readers.reload}/>}
    {sumup && <SumUp account={sumup} setData={setData} reloadReaders={readers.reload}/>}
    {connected.length > 0 && <Readers readers={readers} connected={connected}/>}
  </section>;
}

function Disconnect({provider, name, setData, reloadReaders, action}) {
  async function disconnect() {
    if (!await ask(`Disconnect ${name}? Its card readers${provider === 'stripe' ? ' and online payment' : ''} stop working in TableMan. Payments already made stay in your ${name} account.`, {action: 'Disconnect', danger: true})) return;
    action.run(async () => {
      await api(`/payments/${provider}`, send('DELETE'));
      setData(await api('/payments'));
      reloadReaders();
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
  function setOnline(online_enabled) {
    action.run(async () => setData(await api('/payments/stripe', send('PUT', {online_enabled}))),
      online_enabled ? 'Guests can pay online again.' : 'Online payment is off. Guests pay in person.');
  }
  return <div className="card settings">
    <h3>Stripe</h3>
    <p>Online payment when guests order: card, Apple Pay, Google Pay, and local methods such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna. Also Stripe's card readers (Stripe Reader S700, BBPOS WisePOS E) at the table.</p>
    {account.connected ? <>
      <p><strong>Connected{account.account_name ? ` to ${account.account_name}` : ''}</strong> · key {account.key_hint}{account.test_mode ? ' · test mode (no real money)' : ''}</p>
      <label className="delivery-toggle"><input type="checkbox" checked={account.online_enabled} disabled={action.busy}
        onChange={event => setOnline(event.target.checked)}/> Guests can pay online when they order</label>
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
      ? <ul>{list.map(r => <li key={r.id}><strong>{r.label}</strong> · {r.provider === 'stripe' ? 'Stripe' : 'SumUp'}
        {r.online === true ? ' · online' : r.online === false ? ' · offline' : ''}{r.simulated ? ' · simulated' : ''}</li>)}</ul>
      : <p>No readers yet.</p>}
    <form onSubmit={pair}>
      <h3>Pair a reader</h3>
      <p><strong>SumUp Solo:</strong> on the reader, open Connections → API → Connect and enter the code it shows. <strong>Stripe:</strong> enter the registration code the reader shows (Stripe needs a location under Terminal → Locations first); in test mode, <code>simulated-wpe</code> adds a simulated reader.</p>
      <label>Account<select name="provider" defaultValue={connected[0].provider}>
        {connected.map(p => <option key={p.provider} value={p.provider}>{p.provider === 'stripe' ? 'Stripe' : 'SumUp'}</option>)}
      </select></label>
      <label>Code<input name="code" required autoComplete="off"/></label>
      <label>Name<input name="label" placeholder="Counter" maxLength={60}/></label>
      <p role="status">{action.message}</p>
      <button className="secondary" disabled={action.busy}>{action.busy ? 'Pairing…' : 'Pair reader'}</button>
    </form>
  </div>;
}
