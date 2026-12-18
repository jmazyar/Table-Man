import React from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';

/** Connecting the restaurant's own Stripe account, so guests can pay online when they order. */
export default function Payments() {
  const {data, error, setData} = useResource('/payments');
  const action = useAction();
  const stripe = data?.providers.find(p => p.provider === 'stripe');

  function connect(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {secret_key} = Object.fromEntries(new FormData(form));
    action.run(async () => {
      setData(await api('/payments/stripe', send('PUT', {secret_key, online_enabled: true})));
      form.reset();
    }, 'Stripe is connected. Guests can now choose "Pay online now" when they order.');
  }

  function setOnline(online_enabled) {
    action.run(async () => setData(await api('/payments/stripe', send('PUT', {online_enabled}))),
      online_enabled ? 'Guests can pay online again.' : 'Online payment is off. Guests pay in person.');
  }

  async function disconnect() {
    if (!await ask('Disconnect Stripe? Guests can no longer pay online. Payments already made stay in your Stripe account.', {action: 'Disconnect', danger: true})) return;
    action.run(async () => {
      await api('/payments/stripe', send('DELETE'));
      setData(await api('/payments'));
    }, 'Stripe is disconnected.');
  }

  return <section>
    <p className="eyebrow">ONLINE PAYMENTS</p><h2>Payments</h2>
    {error && <p role="alert">{error}</p>}
    {!data && !error && <p role="status">Loading…</p>}
    {stripe && <div className="card settings">
      <h3>Stripe</h3>
      <p>Guests pay on Stripe's secure page by card, Apple Pay, Google Pay, and local methods such as WeChat Pay, Alipay, iDEAL, Bancontact, BLIK or Klarna. The money goes straight to your own Stripe account. The kitchen sees an order once it is paid.</p>
      {stripe.connected ? <>
        <p><strong>Connected{stripe.account_name ? ` to ${stripe.account_name}` : ''}</strong> · key {stripe.key_hint}{stripe.test_mode ? ' · test mode (no real money)' : ''}</p>
        <label className="delivery-toggle"><input type="checkbox" checked={stripe.online_enabled} disabled={action.busy}
          onChange={event => setOnline(event.target.checked)}/> Guests can pay online when they order</label>
        <p role="status">{action.message}</p>
        <button type="button" className="delete-button" onClick={disconnect} disabled={action.busy}>Disconnect</button>
      </> : <form onSubmit={connect}>
        <ol>
          <li>Create a Stripe account at <a href="https://dashboard.stripe.com/register" target="_blank" rel="noreferrer">stripe.com</a>, or sign in.</li>
          <li>In <a href="https://dashboard.stripe.com/settings/payment_methods" target="_blank" rel="noreferrer">Payment methods</a>, turn on the methods your guests use, such as WeChat Pay or Alipay.</li>
          <li>Under <a href="https://dashboard.stripe.com/apikeys" target="_blank" rel="noreferrer">Developers → API keys</a>, copy the secret key. Start with a test key (sk_test_…) and try an order with card 4242 4242 4242 4242.</li>
        </ol>
        <label>Secret key<input name="secret_key" type="password" required autoComplete="off" placeholder="sk_live_… or sk_test_…"/></label>
        <p role="alert">{action.message}</p>
        <button disabled={action.busy}>{action.busy ? 'Checking…' : 'Connect Stripe'}</button>
      </form>}
      <p><small>The key stays in TableMan's database on this computer. It is not part of backup files, so enter it again after restoring on a new computer. Guests who pay online need to reach TableMan from their own phone, on your Wi-Fi or through a public address.</small></p>
    </div>}
  </section>;
}
