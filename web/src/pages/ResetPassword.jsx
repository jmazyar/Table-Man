import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {useAction} from '../lib/hooks';

export default function ResetPassword({token, onDone}) {
  const {busy, message, setMessage, run} = useAction();
  const [done, setDone] = useState(false);
  function submit(event) {
    event.preventDefault();
    const {password, confirm} = Object.fromEntries(new FormData(event.currentTarget));
    if (password !== confirm) { setMessage('The passwords do not match.'); return; }
    run(async () => { await api('/password/reset', send('POST', {token, password})); setDone(true); });
  }
  return <div className="auth">
    <div><p className="eyebrow">ACCOUNT RECOVERY</p><h1>Choose a new password.</h1><p className="lead">Every device signed in to this account will be signed out.</p></div>
    {done
      ? <div className="card"><h2>Password changed</h2><p>You can now sign in with your new password.</p><button onClick={onDone}>Go to sign in</button></div>
      : <form className="card" onSubmit={submit}>
        <h2>New password</h2>
        <label>New password<input name="password" type="password" minLength="8" maxLength="72" required autoComplete="new-password"/></label>
        <label>Repeat new password<input name="confirm" type="password" minLength="8" maxLength="72" required autoComplete="new-password"/></label>
        <p role="alert">{message}</p>
        <button disabled={busy}>{busy ? 'Saving…' : 'Save password'}</button>
      </form>}
  </div>;
}
