import React, {useCallback, useEffect, useState} from 'react';
import Header from './components/Header';
import Landing from './pages/Landing';
import Auth from './pages/Auth';
import ResetPassword from './pages/ResetPassword';
import Dashboard from './dashboard/Dashboard';
import KitchenScreen from './dashboard/KitchenScreen';
import CheckoutScreen from './dashboard/CheckoutScreen';
import Kiosk from './dashboard/Kiosk';
import ReceiptPage from './guest/Receipt';
import GuestPage from './guest/GuestPage';
import {session} from './lib/api';
import {base, slugFromPath} from './lib/format';
import DemoBar from './components/DemoBar';

/**
 * Routes:
 *   /r/<slug>[?table=N]   guest page (also ?restaurant=<slug>); #book reservations, #wait the waitlist
 *   /?reset=<token>       choose a new password
 *   /?owner=1             dashboard or sign in
 *   /?kitchen=1           full-screen kitchen display
 *   /?checkout=1          checkout screen for guests at the counter
 *   /?kiosk=1             self-order kiosk; /?kiosk=scan the self-checkout
 *   /?receipt=<token>     a guest's receipt
 *   /                     landing page
 */
/** The full-screen page the address names, for a signed-in device, or the dashboard. */
const signedInMode = params => ['kitchen', 'checkout', 'kiosk'].find(key => params.has(key)) || 'dashboard';

export default function App() {
  const params = new URLSearchParams(location.search);
  const slug = slugFromPath(location.pathname) || params.get('restaurant');
  const resetToken = params.get('reset');
  const receiptToken = params.get('receipt');
  const [signedIn, setSignedIn] = useState(() => Boolean(session.token()));
  const [mode, setMode] = useState(() => {
    const hasToken = Boolean(session.token());
    if (resetToken) return 'reset';
    if (receiptToken) return 'receipt';
    if (['owner', 'kitchen', 'checkout', 'kiosk'].some(key => params.has(key))) return hasToken ? signedInMode(params) : 'login';
    return 'landing';
  });

  const logout = useCallback(() => {
    session.clear();
    setSignedIn(false);
    setMode('landing');
  }, []);

  useEffect(() => {
    const expired = () => { session.clear(); setSignedIn(false); setMode(current => ['dashboard', 'kitchen', 'checkout', 'kiosk'].includes(current) ? 'login' : current); };
    window.addEventListener('tableman:unauthorized', expired);
    return () => window.removeEventListener('tableman:unauthorized', expired);
  }, []);

  useEffect(() => {
    function syncSession(event) {
      if (event.key !== session.key && event.key !== null) return;
      const hasToken = Boolean(session.token());
      setSignedIn(hasToken);
      if (!hasToken) setMode('landing');
    }
    window.addEventListener('storage', syncSession);
    return () => window.removeEventListener('storage', syncSession);
  }, []);

  function finishReset() {
    history.replaceState(null, '', `${base}?owner=1`);
    setMode('login');
  }

  const inManagement = !slug && (mode === 'dashboard' || mode === 'kitchen');
  // The demo keeps its bar on these screens too, as the way back to the rest of the demo.
  const demoBar = import.meta.env.VITE_DEMO && <DemoBar/>;
  if (mode === 'checkout' && !slug) return <>{demoBar}<main className="checkout-main"><CheckoutScreen/></main></>;
  if (mode === 'kiosk' && !slug) return <>{demoBar}<main className="checkout-main kiosk-main"><Kiosk scan={params.get('kiosk') === 'scan'}/></main></>;
  let page;
  if (slug) page = <GuestPage slug={slug} initialTable={params.has('table') ? Number(params.get('table')) : null} reservationToken={params.get('reservation')}
    waitToken={params.get('wait')}/>;
  else if (mode === 'receipt') page = <ReceiptPage token={receiptToken}/>;
  else if (mode === 'reset') page = <ResetPassword token={resetToken} onDone={finishReset}/>;
  else if (mode === 'kitchen') page = <KitchenScreen/>;
  else if (mode === 'dashboard') page = <Dashboard logout={logout} onTokenChange={() => setSignedIn(true)}/>;
  else if (mode === 'landing') page = <Landing open={setMode} signedIn={signedIn} onLogout={logout}/>;
  else page = <Auth mode={mode} setMode={setMode} onLogin={() => { setSignedIn(true); setMode(signedInMode(params)); }}/>;

  return <>
    {demoBar}
    <Header signedIn={signedIn} inManagement={inManagement} onLogout={logout}/>
    <main>{page}</main>
  </>;
}
