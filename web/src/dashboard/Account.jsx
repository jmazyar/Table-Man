import React from 'react';
import {ask} from '../components/Ask';
import {api, send, session} from '../lib/api';
import {useAction} from '../lib/hooks';

export default function Account({me, logout, onTokenChange}) {
  const password = useAction();
  const removal = useAction();
  function changePassword(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    if (values.new_password !== values.confirm) { password.setMessage('The new passwords do not match.'); return; }
    password.run(async () => {
      const result = await api('/password', send('PUT', {current_password: values.current_password, new_password: values.new_password}));
      session.set(result.token);
      onTokenChange?.();
      form.reset();
    }, 'Password changed. Other devices have been signed out.');
  }
  async function deleteAccount(event) {
    event.preventDefault();
    const values = Object.fromEntries(new FormData(event.currentTarget));
    if (!await ask('Permanently delete your account and all restaurant data, including team accounts?', {action: 'Delete everything', danger: true})) return;
    removal.run(async () => { await api('/me', send('DELETE', values)); logout(); });
  }
  return <section>
    <p className="eyebrow">YOUR ACCOUNT</p><h2>Account</h2>
    <p>Signed in as {me.user_name} ({me.user_email}).</p>
    <form className="card settings" onSubmit={changePassword}>
      <h3>Change password</h3>
      <label>Current password<input name="current_password" type="password" required autoComplete="current-password"/></label>
      <label>New password<input name="new_password" type="password" minLength="8" maxLength="72" required autoComplete="new-password"/></label>
      <label>Repeat new password<input name="confirm" type="password" minLength="8" maxLength="72" required autoComplete="new-password"/></label>
      <p role="status">{password.message}</p>
      <button disabled={password.busy}>Change password</button>
    </form>
    {me.role === 'owner' && <div className="card settings account-delete">
      <h3>Delete account</h3>
      <p>Permanently delete your account, restaurant, menu, orders, reservations and team accounts.</p>
      <form onSubmit={deleteAccount}>
        <label>Confirm your password<input name="password" type="password" required autoComplete="current-password"/></label>
        <p role="alert">{removal.message}</p>
        <button className="delete-button" disabled={removal.busy}>Delete account</button>
      </form>
    </div>}
  </section>;
}
