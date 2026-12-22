import React from 'react';
import {api, send} from '../lib/api';
import {base} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

const KIND = {reader: 'on the card reader', scan: 'code scanned with the app', phone: 'code opens a payment page on the phone', cash: 'confirmed by staff',
  transfer: 'bank app code, confirmed by staff'};

/** The bank details each bank code scheme needs, by the scheme of the restaurant's currency. */
const BANK = {
  epc: {title: 'Bank transfer code (SEPA)', about: 'A "GiroCode" that most banking apps in Germany, Austria, the Netherlands, Belgium, Finland and other euro countries scan: it fills in your account, the amount and a reference.',
    fields: [['name', 'Account holder', 'Garden Table GmbH'], ['iban', 'IBAN', 'DE89 3704 0044 0532 0130 00'], ['bic', 'BIC (optional)', '']]},
  paynow: {title: 'PayNow code', about: 'An SGQR PayNow code with the amount, for any Singapore banking app or PayLah!. Free, straight to your bank account.',
    fields: [['name', 'Name shown to guests', 'Garden Table'], ['id', 'Mobile number or UEN', '9123 4567 or 201912345K']]},
  upi: {title: 'UPI code', about: 'A UPI code with the amount for Google Pay, PhonePe, Paytm or any bank app.',
    fields: [['name', 'Name shown to guests', 'Garden Table'], ['vpa', 'UPI ID', 'gardentable@okhdfcbank']]},
  pix: {title: 'Pix code', about: 'A Pix code (BR Code) with the amount, for any Brazilian banking app.',
    fields: [['name', 'Account holder (no accents)', 'Garden Table'], ['city', 'City (no accents)', 'Sao Paulo'], ['key', 'Pix key', 'CPF, CNPJ, phone, email or random key']]},
  promptpay: {title: 'PromptPay code', about: 'A Thai QR Payment code with the amount, for any Thai banking app.',
    fields: [['id', 'Mobile number or 13-digit ID', '081 234 5678']]},
  swiss: {title: 'Swiss QR-bill code', about: 'The payment part of a QR-bill, which every Swiss banking app scans: it fills in your account, the amount and a reference. Use your normal IBAN, not a QR-IBAN.',
    fields: [['name', 'Account holder', 'Garden Table GmbH'], ['iban', 'IBAN', 'CH93 0076 2011 6238 5295 7'], ['street', 'Street (optional)', 'Bahnhofstrasse'],
      ['house', 'Building number (optional)', '1'], ['postcode', 'Postcode', '8001'], ['town', 'Town', 'Zürich']]},
  vietqr: {title: 'VietQR code', about: 'A VietQR code with the amount and a reference, for any Vietnamese banking app.',
    fields: [['bank', 'Bank', 'Choose your bank or enter its 6-digit code'], ['account', 'Account number', '0071001234567'], ['name', 'Account holder (optional)', 'NGUYEN VAN A']]},
  duitnow: {title: 'DuitNow QR code', about: 'Your shop\'s DuitNow QR code from your bank, with the amount of each bill added, for any Malaysian banking app or Touch \'n Go.',
    fields: [['code', 'Text of your DuitNow QR code', '00020101021126…']], paste: true},
  qris: {title: 'QRIS code', about: 'Your shop\'s QRIS code from your bank or payment app, with the amount of each bill added, for any Indonesian banking app, GoPay, OVO or DANA.',
    fields: [['code', 'Text of your QRIS code', '00020101021126…']], paste: true},
};

/** Vietnamese banks and their codes (BIN) for VietQR. */
const VIET_BANKS = [['970436', 'Vietcombank'], ['970415', 'VietinBank'], ['970418', 'BIDV'], ['970405', 'Agribank'], ['970407', 'Techcombank'],
  ['970422', 'MB Bank'], ['970416', 'ACB'], ['970432', 'VPBank'], ['970403', 'Sacombank'], ['970423', 'TPBank']];

/** Reads a QR code from a photo, where the browser can (Chrome on Android, Mac and ChromeOS). */
async function readCode(file) {
  const found = await new window.BarcodeDetector({formats: ['qr_code']}).detect(await createImageBitmap(file));
  if (!found.length) throw new Error('No QR code found in this photo. Try a sharper photo, or paste the text.');
  return found[0].rawValue;
}

/** One field of the bank details form. */
function BankField({name, label, placeholder, value, paste}) {
  const required = !label.includes('optional');
  const [text, setText] = React.useState(value);
  const [problem, setProblem] = React.useState('');
  if (paste) return <label>{label}
    <textarea name={name} value={text} onChange={e => setText(e.target.value)} placeholder={placeholder} required rows={3} spellCheck={false}/>
    <small>Scan the code on your shop&apos;s sticker with your phone&apos;s camera or Google Lens, copy the text it shows and paste it here.</small>
    {'BarcodeDetector' in window && <input type="file" accept="image/*" aria-label="Read the code from a photo"
      onChange={e => e.target.files[0] && readCode(e.target.files[0]).then(code => { setText(code); setProblem(''); }, error => setProblem(error.message))}/>}
    {problem && <small role="alert">{problem}</small>}
  </label>;
  if (name === 'bank') return <label>{label}
    <input name={name} defaultValue={value} placeholder={placeholder} required list="viet-banks" autoComplete="off"/>
    <datalist id="viet-banks">{VIET_BANKS.map(([bin, bank]) => <option key={bin} value={bin}>{bank}</option>)}</datalist>
  </label>;
  return <label>{label}<input name={name} defaultValue={value} placeholder={placeholder} required={required} autoComplete="off"/></label>;
}

/** Bank details for transfer codes: no payment provider; staff confirm the money arrived. */
export function BankSettings({data, setData}) {
  const action = useAction();
  const scheme = BANK[data.bank_scheme];
  if (!scheme) return <div className="card settings">
    <h3>Bank transfer codes</h3>
    <p>Bank transfer codes are available in euros, Swiss francs, Singapore dollars, Indian rupees, Brazilian reais, Thai baht, Malaysian ringgit, Indonesian rupiah and Vietnamese dong. Your currency is {data.currency}.</p>
  </div>;
  const saved = data.bank?.scheme === data.bank_scheme ? data.bank : {};
  function save(event) {
    event.preventDefault();
    const bank = Object.fromEntries(new FormData(event.currentTarget));
    action.run(async () => setData(await api('/checkout', send('PUT', {bank}))), 'Saved. The checkout screen now offers this code.');
  }
  const remove = () => action.run(async () => setData(await api('/checkout', send('PUT', {bank: {}}))), 'Bank details removed.');
  return <form className="card settings" onSubmit={save} key={JSON.stringify(saved)}>
    <h3>{scheme.title}</h3>
    <p>{scheme.about} No payment provider takes a fee: the money goes straight to your account. Your bank's usual charges for incoming transfers still apply. Check your banking app, then tap
      <strong> Staff: payment received</strong> and enter your password, as with cash.</p>
    {scheme.fields.map(([name, label, placeholder]) => <BankField key={name} name={name} label={label} placeholder={placeholder} value={saved[name] || ''} paste={scheme.paste}/>)}
    <p role="status">{action.message}</p>
    <div className="guest-actions">
      <button disabled={action.busy}>Save</button>
      {data.bank && <button type="button" className="text danger" disabled={action.busy} onClick={remove}>Remove</button>}
    </div>
  </form>;
}

/** Sets up the checkout screen: which payment methods it offers, and the receipt printer. */
export default function CheckoutSettings({me}) {
  const {data, error, setData} = useResource('/checkout');
  const action = useAction();
  const methods = data?.methods || [];

  function toggle(id, shown) {
    const hidden = methods.filter(m => m.hidden && m.id !== id).map(m => m.id).concat(shown ? [] : [id]);
    action.run(async () => setData(await api('/checkout', send('PUT', {hidden}))));
  }
  function savePrinter(event) {
    event.preventDefault();
    const {receipt_printer, kitchen_printer} = Object.fromEntries(new FormData(event.currentTarget));
    action.run(async () => setData(await api('/checkout', send('PUT', {receipt_printer, kitchen_printer}))), 'Printers saved.');
  }

  return <section>
    <p className="eyebrow">CHECKOUT SCREEN</p><h2>Checkout screen</h2>
    <p>A touch screen at the counter where guests pay by themselves, like a self-checkout: they find their table or order,
      check the items, choose how to pay, and get a receipt on paper or on their phone.</p>
    <div className="card settings">
      <h3>Start it</h3>
      <ol>
        <li>On a tablet at the counter, sign in to TableMan and open this page.</li>
        <li>Tap <strong>Open the checkout screen</strong>, then <strong>Full screen</strong>. Turn the tablet to face guests.</li>
        <li>To leave it, tap <strong>Staff</strong> and enter your password.</li>
      </ol>
      <a className="button-link" href={`${base}?checkout=1`}>Open the checkout screen</a>
    </div>
    <div className="card settings">
      <h3>Ways to pay</h3>
      <p>These depend on your currency ({me.currency}) and the accounts connected under Payments. Codes from Stripe need the
        method turned on in your Stripe dashboard (Settings → Payment methods); WeChat Pay, Alipay, PayNow and GrabPay are
        available to Stripe accounts in some countries only.</p>
      {error && <p role="alert">{error}</p>}
      {!data && !error && <p role="status">Loading…</p>}
      {methods.map(m => <label key={m.id} className="delivery-toggle">
        <input type="checkbox" checked={!m.hidden} disabled={action.busy} onChange={event => toggle(m.id, event.target.checked)}/>
        {' '}<strong>{m.label}</strong> · {KIND[m.kind]}{m.id.includes(':') ? ` · ${m.id.split(':')[0][0].toUpperCase()}${m.id.split(':')[0].slice(1)}` : ''}
      </label>)}
      {data && methods.every(m => m.kind === 'cash' || m.kind === 'transfer') && <p>Connect Stripe, Mollie, PayPal or SumUp under More → Payments for cards and apps.</p>}
    </div>
    {data && <BankSettings data={data} setData={setData}/>}
    <form className="card settings" onSubmit={savePrinter}>
      <h3>Printers</h3>
      <p>Receipts print through the tablet's print dialog. A network receipt printer (most thermal printers with a network
        port, using ESC/POS) can also print straight from TableMan: enter its address. Letters other than A–Z print best
        through the print dialog.</p>
      <label>Receipt printer<input name="receipt_printer" defaultValue={data?.receipt_printer || ''} key={`r${data?.receipt_printer || ''}`}
        placeholder="192.168.1.50 or 192.168.1.50:9100" autoComplete="off"/></label>
      <label>Kitchen printer <span className="optional">(optional, can be the same printer)</span>
        <input name="kitchen_printer" defaultValue={data?.kitchen_printer || ''} key={`k${data?.kitchen_printer || ''}`}
          placeholder="192.168.1.51" autoComplete="off"/></label>
      <small>With a kitchen printer, each order prints as a kitchen ticket when the kitchen accepts it.</small>
      <p role="status">{action.message}</p>
      <button disabled={action.busy}>Save</button>
    </form>
  </section>;
}
