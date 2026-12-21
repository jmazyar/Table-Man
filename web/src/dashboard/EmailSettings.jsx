import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';

/** Free email accounts TableMan can send from, with their mail server settings. */
const PRESETS = [
  {id: 'gmail', label: 'Gmail', host: 'smtp.gmail.com', port: 587, security: 'starttls',
    help: 'Use your Gmail address. For the password, turn on 2-Step Verification in your Google Account, then make an app password under Security → App passwords, and paste it here without spaces.'},
  {id: 'brevo', label: 'Brevo (free: 300 emails a day)', host: 'smtp-relay.brevo.com', port: 587, security: 'starttls',
    help: 'Make a free Brevo account and add your email address as a sender. Under SMTP & API, copy the SMTP login and make an SMTP key: they are the user name and password here.'},
  {id: 'zoho', label: 'Zoho Mail', host: 'smtp.zoho.com', port: 587, security: 'starttls',
    help: 'Use your Zoho Mail address and an app password (My Account → Security → App passwords). Accounts in Europe use smtp.zoho.eu, in India smtp.zoho.in.'},
  {id: 'icloud', label: 'iCloud Mail', host: 'smtp.mail.me.com', port: 587, security: 'starttls',
    help: 'Use your iCloud email address and an app-specific password from account.apple.com (Sign-In and Security).'},
  {id: 'other', label: 'Other email provider', host: '', port: 587, security: 'starttls',
    help: 'Your email provider lists its SMTP server, port and whether it uses STARTTLS or SSL/TLS in its help pages.'},
];

/**
 * The email account TableMan sends from: password resets, booking emails and "your table is
 * ready" messages. Set by the person who set TableMan up; it is the same for every restaurant on
 * this computer.
 */
export default function EmailSettings({me}) {
  const email = useResource('/installation/email');
  const action = useAction();
  const test = useAction();
  const [preset, setPreset] = useState(null);
  const data = email.data;
  if (!data) return <div className="card settings"><h3>Email</h3><p role="status">{email.error || 'Loading…'}</p></div>;

  const known = PRESETS.find(p => p.host && p.host === data.host);
  const chosen = PRESETS.find(p => p.id === preset) || known || (data.host ? PRESETS.at(-1) : PRESETS[0]);
  const fields = preset ? chosen : {...chosen, host: data.host || chosen.host, port: data.port || chosen.port, security: data.security || chosen.security};

  function save(event) {
    event.preventDefault();
    const d = Object.fromEntries(new FormData(event.currentTarget));
    d.port = Number(d.port);
    action.run(async () => { email.setData(await api('/installation/email', send('PUT', d))); setPreset(null); }, 'Email account saved. Send a test email to check it.');
  }
  const remove = () => action.run(async () => email.setData(await api('/installation/email', {method: 'DELETE'})), 'Email account removed.');
  function sendTest(event) {
    event.preventDefault();
    const {to} = Object.fromEntries(new FormData(event.currentTarget));
    test.run(() => api('/installation/email/test', send('POST', {to})), `Test email sent to ${to}. Check the inbox, and the spam folder.`);
  }

  return <div className="card settings email-settings">
    <h3>Email</h3>
    <p>TableMan sends password resets, booking confirmations and "your table is ready" messages from an email account.
      A free Gmail or Brevo account works well.</p>
    {data.from_environment ? <p>Email is set with the MAIL_ settings when TableMan starts{data.enabled ? '' : ', but the mail server could not be used: check them'}.</p> : <>
      <p className={data.enabled ? 'cash-ok' : 'qr-notice'}>{data.enabled ? `Email is on: sending as ${data.from_address || data.username}.` : 'Email is off: guests get no emails, and password reset links appear in the TableMan window.'}</p>
      <form onSubmit={save} key={`${chosen.id}-${data.host}`}>
        <label>Email account
          <select value={chosen.id} onChange={e => setPreset(e.target.value)}>
            {PRESETS.map(p => <option key={p.id} value={p.id}>{p.label}</option>)}
          </select>
        </label>
        <p className="hint">{chosen.help}</p>
        <div className={chosen.id === 'other' ? 'form-row' : 'visually-hidden'}>
          <label>Mail server<input name="host" required defaultValue={fields.host} placeholder="smtp.example.com" autoComplete="off"/></label>
          <label>Port<input name="port" type="number" min="1" max="65535" required defaultValue={fields.port}/></label>
          <label>Security<select name="security" defaultValue={fields.security}>
            <option value="starttls">STARTTLS (port 587)</option>
            <option value="tls">SSL/TLS (port 465)</option>
            <option value="none">None (local mail server)</option>
          </select></label>
        </div>
        <label>User name<input name="username" defaultValue={data.username} placeholder="bookings@gmail.com" autoComplete="off"/></label>
        <label>Password{data.password_set && <span className="optional"> (saved; leave empty to keep it)</span>}
          <input name="password" type="password" autoComplete="new-password" required={!data.password_set}/></label>
        <div className="form-row">
          <label>Sender name<input name="from_name" maxLength="100" defaultValue={data.from_name || me.name}/></label>
          <label>Sender address <span className="optional">(if not the user name)</span><input name="from_address" type="email" defaultValue={data.from_address}/></label>
        </div>
        <p role="status">{action.message}</p>
        <div className="guest-actions">
          <button disabled={action.busy}>Save</button>
          {data.host && <button type="button" className="text danger" disabled={action.busy} onClick={remove}>Remove</button>}
        </div>
      </form>
    </>}
    {data.enabled && <form className="input-with-button" onSubmit={sendTest}>
      <label>Send a test email to<input name="to" type="email" required defaultValue={me.user_email}/></label>
      <button className="secondary" disabled={test.busy}>{test.busy ? 'Sending…' : 'Send test'}</button>
    </form>}
    {test.message && <p role="status">{test.message}</p>}
    <small>The account is kept in settings.json in TableMan's data folder, on this computer only.</small>
  </div>;
}
