import React, {useEffect, useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {time} from '../lib/format';
import {useAction, usePolling} from '../lib/hooks';

/**
 * The waitlist for walk-in guests, opened from the QR code at the door (#wait). After joining,
 * the guest keeps this page open: it shows their place in line and says when their table is
 * ready, with a vibration on phones that have one.
 */
export default function Waitlist({slug, restaurant, initialToken, shown = true}) {
  const key = `tableman_wait_${slug}`;
  const path = `/public/${encodeURIComponent(slug)}/waitlist`;
  const [token, setToken] = useState(() => initialToken || localStorage.getItem(key));
  const [entry, setEntry] = useState(null);
  const [waiting, setWaiting] = useState(null);
  const {busy, message, run} = useAction();
  const called = entry?.status === 'called';

  useEffect(() => { if (initialToken) localStorage.setItem(key, initialToken); }, [initialToken]);
  const forget = () => { localStorage.removeItem(key); setToken(null); setEntry(null); };

  // Asked again only while it can change: a place in the queue, or the queue length while shown.
  const finished = entry && !['waiting', 'called'].includes(entry.status);
  usePolling(async () => {
    if (finished || (!token && !shown)) return;
    try {
      if (token) setEntry(await api(`${path}/${encodeURIComponent(token)}`));
      else setWaiting(await api(path));
    } catch (e) {
      if (e.status === 404 && token) forget();
    }
  }, 10000, [token, finished, shown]);

  useEffect(() => {
    if (!called) return;
    // Browsers only let a page vibrate after the guest has touched it; asking before that is refused
    // with a console error, so ask only when it can work.
    if (navigator.userActivation?.hasBeenActive ?? true) navigator.vibrate?.([400, 200, 400, 200, 400]);
    const previous = document.title;
    document.title = 'Your table is ready';
    return () => { document.title = previous; };
  }, [called]);

  function join(event) {
    event.preventDefault();
    const values = Object.fromEntries(new FormData(event.currentTarget));
    run(async () => {
      const joined = await api(path, send('POST', {...values, party_size: Number(values.party_size)}));
      localStorage.setItem(key, joined.token);
      setToken(joined.token);
      setEntry(await api(`${path}/${encodeURIComponent(joined.token)}`));
    });
  }

  async function leave() {
    if (!await ask('Leave the waitlist? You lose your place in line.', {action: 'Leave', danger: true})) return;
    run(async () => { await api(`${path}/${encodeURIComponent(token)}/leave`, send('POST', {})); forget(); }, 'You left the waitlist.');
  }

  if (!restaurant.waitlist_enabled && !token) return <section className="guest-waitlist" id="wait"><div className="card"><p>{restaurant.name} has no waitlist right now. Please ask a member of staff.</p></div></section>;

  return <section className="guest-waitlist" id="wait">
    <p className="eyebrow">WALK-INS</p>
    <h2>Waitlist</h2>
    {message && <p role="status">{message}</p>}
    {token && entry ? <div className={`card waitlist-place ${called ? 'called' : ''}`} role="status" aria-live="assertive">
      {called ? <>
        <h3>Your table is ready!</h3>
        <p>Please come to the entrance{entry.table_number ? `: table ${entry.table_number}` : ''}.</p>
      </> : entry.status === 'waiting' ? <>
        <p className="waitlist-number">{entry.ahead === 0 ? 'You are next' : <>{entry.ahead} {entry.ahead === 1 ? 'party' : 'parties'} ahead of you</>}</p>
        <p>{entry.guest_name}, party of {entry.party_size}. Joined at {time(entry.created_at)}.</p>
        <p>Keep this page open. It tells you when your table is ready.</p>
      </> : <>
        <h3>{entry.status === 'seated' ? 'Enjoy your meal!' : 'You are no longer on the waitlist.'}</h3>
      </>}
      {['waiting', 'called'].includes(entry.status)
        ? <button type="button" className="secondary" disabled={busy} onClick={leave}>Leave the waitlist</button>
        : <button type="button" className="secondary" onClick={forget}>Done</button>}
    </div> : !token && <form className="card booking-form" onSubmit={join}>
      <p>{waiting?.waiting ? `${waiting.waiting} ${waiting.waiting === 1 ? 'party is' : 'parties are'} waiting.` : 'No one is waiting right now.'} Join the line and we will tell you here when your table is ready.</p>
      <div className="form-row">
        <label>Name<input name="guest_name" required maxLength="120" autoComplete="given-name"/></label>
        <label>How many?<input name="party_size" type="number" min="1" max="100" defaultValue="2" required/></label>
      </div>
      <label>Phone or email <span className="optional">(optional)</span><input name="contact" maxLength="200" autoComplete="email"/></label>
      <button disabled={busy}>Join the waitlist</button>
    </form>}
  </section>;
}
