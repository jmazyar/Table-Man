import React, {useState} from 'react';
import {api, send, session} from '../lib/api';
import {useAction} from '../lib/hooks';

/** Sign in, registration and the request for a password reset link. */
export default function Auth({mode, setMode, onLogin}) {
  const {busy, message, setMessage, run} = useAction();
  const [sent, setSent] = useState(false);
  const titles = {register: 'Create your restaurant', login: 'Welcome back', forgot: 'Reset your password'};

  function submit(event) {
    event.preventDefault();
    const values = Object.fromEntries(new FormData(event.currentTarget));
    if (mode === 'forgot') {
      run(async () => { await api('/password/forgot', send('POST', values)); setSent(true); });
      return;
    }
    run(async () => {
      const result = await api(mode === 'register' ? '/register' : '/login', send('POST', values));
      session.set(result.token);
      // A new restaurant starts with the quick start: details, menu and payments on one page.
      if (mode === 'register') location.hash = 'start';
      onLogin();
    });
  }
  function switchTo(next) { setMessage(''); setSent(false); setMode(next); }

  return <div className="auth">
    <div>
      <p className="eyebrow">Welcome to TableMan</p>
      <h1>A better seat at the table.</h1>
      <p className="lead">Manage your restaurant and welcome your guests. Staff sign in here with the account their restaurant created for them.</p>
    </div>
    <form className="card" onSubmit={submit}>
      <h2>{titles[mode]}</h2>
      {mode === 'register' && <label>Restaurant name<input name="name" required maxLength="120" autoComplete="organization"/></label>}
      <label>Email<input name="email" type="email" required maxLength="200" autoComplete="email"/></label>
      {mode !== 'forgot' && <label>Password<input name="password" type="password" minLength={mode === 'register' ? 8 : undefined} maxLength="72" required autoComplete={mode === 'register' ? 'new-password' : 'current-password'}/></label>}
      {mode === 'forgot' && <p>{sent ? 'If an account uses this email, a reset link is on its way. The link works for one hour.' : 'Enter your account email and we will send you a link to choose a new password.'}</p>}
      <p role="alert">{message}</p>
      {!(mode === 'forgot' && sent) && <button disabled={busy}>{busy ? 'Please wait…' : mode === 'register' ? 'Create account' : mode === 'login' ? 'Sign in' : 'Send reset link'}</button>}
      <div className="auth-links">
        {mode === 'login' && <button type="button" className="text" onClick={() => switchTo('forgot')}>Forgot your password?</button>}
        <button type="button" className="text" onClick={() => switchTo(mode === 'register' ? 'login' : mode === 'login' ? 'register' : 'login')}>
          {mode === 'register' ? 'Already have an account? Sign in' : mode === 'login' ? 'New to TableMan? Create an account' : 'Back to sign in'}
        </button>
      </div>
    </form>
  </div>;
}
