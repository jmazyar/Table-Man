import React from 'react';
import {api, send} from '../lib/api';
import {base} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

/** What the kiosk offers: [setting, label, what it means]. */
const CHOICES = [
  ['Ways to pay', [
    ['card', 'Card at the kiosk', 'On your card reader (Stripe or SumUp, under More → Payments). Place the reader next to the kiosk.'],
    ['qr', 'Code for the guest\'s phone', 'A payment page on the phone, WeChat Pay, or your bank transfer code: the same ways as on the checkout screen.'],
    ['counter', 'Pay at the counter', 'The order goes to the kitchen unpaid; staff take the money as usual.'],
  ]],
  ['Orders', [
    ['eat_in', 'Eat here', 'Guests can choose to eat in the restaurant.'],
    ['takeaway', 'Take away', 'Guests can choose to take their order away.'],
    ['print', 'Print the number', 'Prints the guest\'s number, with what they ordered, on the receipt printer (More → Checkout screen).'],
  ]],
];

/** Sets up the self-order kiosk and the self-checkout. */
export default function KioskSettings({me}) {
  const {data, error, setData} = useResource('/kiosk');
  const action = useAction();
  const toggle = (key, on) => action.run(async () => setData(await api('/kiosk', send('PUT', {[key]: on}))), 'Saved.');

  return <section>
    <p className="eyebrow">SELF-ORDER KIOSK</p><h2>Self-order kiosk and self-checkout</h2>
    <p>A tablet or touch screen in the restaurant where guests order by themselves, like the ordering machines of fast-food
      restaurants: they choose eat here or take away, pick dishes with photos, pay, and get a number to listen for. Their order
      goes to the kitchen like any other, marked as coming from the kiosk.</p>
    <p>The self-checkout works like a supermarket&apos;s: guests scan the barcodes of products, pay and get a receipt. Give your
      products their barcode under More → Menu (Edit a dish).</p>
    <div className="card settings">
      <h3>Start it</h3>
      <ol>
        <li>On the tablet, sign in to TableMan and open this page.</li>
        <li>Tap <strong>Open the kiosk</strong> or <strong>Open the self-checkout</strong>, then touch the screen once: it fills the
          whole screen. To open there every time, choose it on the start page with <strong>Keep this device on the screen I choose next</strong>.</li>
        <li>After a minute without a touch, it asks whether anyone is still there, then starts over for the next guest.</li>
        <li>To leave it, tap <strong>Staff</strong> in the corner and enter your password.</li>
      </ol>
      <div className="guest-actions">
        <a className="button-link" href={`${base}?kiosk=1`}>Open the kiosk</a>
        <a className="button-link secondary-link" href={`${base}?kiosk=scan`}>Open the self-checkout</a>
      </div>
      <small>A USB or Bluetooth barcode scanner works as soon as it is connected. Tablets with Chrome on Android can also scan with their camera.</small>
    </div>
    {error && <p role="alert">{error}</p>}
    {!data && !error && <p role="status">Loading…</p>}
    {data && CHOICES.map(([title, list]) => <div className="card settings" key={title}>
      <h3>{title}</h3>
      {list.map(([key, label, about]) => <label key={key} className="delivery-toggle">
        <input type="checkbox" checked={Boolean(data[key])} disabled={action.busy} onChange={event => toggle(key, event.target.checked)}/>
        {' '}<strong>{label}</strong> · {about}
      </label>)}
    </div>)}
    {me.tax_added && <p>Prices on the kiosk show before tax; the tax is added to the order, as on your guest page.</p>}
    <p role="status">{action.message}</p>
  </section>;
}
