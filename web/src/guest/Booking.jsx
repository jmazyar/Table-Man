import React, {useEffect, useRef, useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {dateTime, localDateInput, reservationStatusLabel, weekdays} from '../lib/format';
import {useStoredList} from '../lib/hooks';

/**
 * Reservation request. With opening hours configured, guests choose from available times;
 * otherwise they enter any date and time and the restaurant decides.
 */
export default function Booking({slug, restaurant, reservationToken}) {
  const [party, setParty] = useState(2);
  const [date, setDate] = useState(localDateInput());
  const [availability, setAvailability] = useState(null);
  const [slot, setSlot] = useState('');
  const [message, setMessage] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [stored, setStored] = useStoredList(`tableman_reservations_${slug}`);
  const pending = useRef(false);
  const hasHours = restaurant.opening_hours.length > 0;

  useEffect(() => {
    if (reservationToken && !stored.some(r => r.token === reservationToken)) setStored(previous => [...previous, {token: reservationToken, at: Date.now()}]);
  }, [reservationToken]);
  useEffect(() => {
    if (!hasHours || !date || party < 1) return;
    let cancelled = false;
    setAvailability(null); setSlot('');
    api(`/public/${encodeURIComponent(slug)}/availability?date=${date}&party=${party}`)
      .then(result => { if (!cancelled) setAvailability(result); })
      .catch(error => { if (!cancelled) setMessage(error.message); });
    return () => { cancelled = true; };
  }, [slug, date, party, hasHours, refresh]);

  async function submit(event) {
    event.preventDefault();
    if (pending.current) return;
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    let startsAt;
    if (hasHours) {
      if (!slot) { setMessage('Choose a time.'); return; }
      startsAt = slot;
    } else {
      const when = new Date(values.starts_at);
      if (!Number.isFinite(when.getTime()) || when <= new Date()) { setMessage('Choose a future date and time.'); return; }
      startsAt = when.toISOString();
    }
    pending.current = true;
    try {
      const result = await api(`/public/${encodeURIComponent(slug)}/reservations`, send('POST', {
        guest_name: values.guest_name, contact: values.contact, note: values.note, party_size: party, starts_at: startsAt,
      }));
      setStored(previous => [...previous, {token: result.token, at: Date.now()}]);
      form.reset(); setSlot('');
      setMessage(result.status === 'confirmed' ? 'Your table is confirmed. See you soon!' : 'Request sent. The restaurant will confirm your booking.');
      if (hasHours) setRefresh(n => n + 1);
    } catch (error) {
      setMessage(error.message);
    } finally {
      pending.current = false;
    }
  }

  return <section id="book">
    <p className="eyebrow">JOIN US</p>
    <h2>Book a table</h2>
    <MyReservations slug={slug} stored={stored} setStored={setStored}/>
    {hasHours && <OpeningHours hours={restaurant.opening_hours} timezone={restaurant.timezone}/>}
    <form className="card booking-form" onSubmit={submit}>
      <div className="form-row">
        <label>Guests<input type="number" min="1" max="500" value={party} onChange={e => setParty(Math.max(1, Number(e.target.value) || 1))} required/></label>
        {hasHours
          ? <label>Date<input type="date" min={localDateInput()} value={date} onChange={e => setDate(e.target.value)} required/></label>
          : <label>Date and time<input name="starts_at" type="datetime-local" required/></label>}
      </div>
      {hasHours && <fieldset className="slots">
        <legend>Available times{availability && availability.timezone !== Intl.DateTimeFormat().resolvedOptions().timeZone ? ` (${availability.timezone} time)` : ''}</legend>
        {!availability ? <p role="status">Checking availability…</p>
          : availability.slots.length ? <div className="slot-grid">{availability.slots.map(s => <button type="button" key={s.starts_at} className={slot === s.starts_at ? '' : 'secondary'} aria-pressed={slot === s.starts_at} onClick={() => setSlot(s.starts_at)}>{s.label}</button>)}</div>
            : <p>{party > availability.max_party_size ? `For groups larger than ${availability.max_party_size}, please contact the restaurant.` : 'No tables are available on this day. Try another date.'}</p>}
      </fieldset>}
      {!hasHours && <p>Your booking is confirmed when the restaurant contacts you.</p>}
      <div className="form-row">
        <label>Your name<input name="guest_name" maxLength="120" required autoComplete="name"/></label>
        <label>Email or phone<input name="contact" minLength="3" maxLength="200" required autoComplete="email"/></label>
      </div>
      <label>Note <span className="optional">(optional)</span><input name="note" maxLength="500" placeholder="e.g. high chair, birthday, allergy"/></label>
      <small>{restaurant.email_enabled
        ? 'With an email address you receive a confirmation and a link to manage your booking.'
        : 'The restaurant confirms your booking by phone or email. You can also follow its status on this page, on this device.'}</small>
      <button disabled={hasHours && !slot}>Request table</button>
      <p role="status">{message}</p>
    </form>
  </section>;
}

function OpeningHours({hours, timezone}) {
  return <details className="card opening-hours">
    <summary>Opening hours</summary>
    <dl>{weekdays.map((name, i) => {
      const day = hours.filter(h => h.weekday === i + 1);
      return <React.Fragment key={name}><dt>{name}</dt><dd>{day.length ? day.map(h => `${h.opens}–${h.closes}`).join(', ') : 'Closed'}</dd></React.Fragment>;
    })}</dl>
    <small>Times are in {timezone}.</small>
  </details>;
}

function MyReservations({slug, stored, setStored}) {
  const [items, setItems] = useState({});
  const [message, setMessage] = useState('');
  const tokens = stored.map(r => r.token).join();
  async function load() {
    // null: the restaurant says the booking does not exist. undefined: no answer, so keep it.
    const results = await Promise.all(stored.map(r => api(`/public/${encodeURIComponent(slug)}/reservations/${encodeURIComponent(r.token)}`)
      .then(data => [r.token, data]).catch(error => [r.token, error.status === 404 ? null : undefined])));
    setItems(previous => {
      const next = {...previous};
      results.forEach(([token, data]) => { if (data !== undefined) next[token] = data; });
      return next;
    });
    if (results.some(([, data]) => data === undefined)) setMessage("Can't reach the restaurant right now. Your bookings are kept; reload the page to check again.");
    const gone = results.filter(([, data]) => data === null || (data && new Date(data.starts_at) < new Date(Date.now() - 864e5))).map(([token]) => token);
    if (gone.length) setStored(previous => previous.filter(r => !gone.includes(r.token)));
  }
  useEffect(() => { if (stored.length) load(); }, [tokens]);
  async function cancel(token) {
    if (!await ask('Cancel this reservation?', {action: 'Cancel reservation', danger: true})) return;
    try { await api(`/public/${encodeURIComponent(slug)}/reservations/${encodeURIComponent(token)}/cancel`, {method: 'POST'}); setMessage('Reservation cancelled.'); await load(); }
    catch (error) { setMessage(error.message); }
  }
  const visible = stored.filter(r => items[r.token]);
  if (!visible.length) return null;
  return <div className="card my-reservations">
    <h3>Your reservations</h3>
    {visible.map(r => {
      const item = items[r.token];
      return <div className="order" key={r.token}>
        <div><strong>{dateTime(item.starts_at)} · {item.party_size} {item.party_size === 1 ? 'guest' : 'guests'}</strong><p>{item.guest_name} · {reservationStatusLabel[item.status]}</p></div>
        {['pending', 'confirmed'].includes(item.status) && new Date(item.starts_at) > new Date() && <button className="secondary" onClick={() => cancel(r.token)}>Cancel</button>}
      </div>;
    })}
    {message && <p role="status">{message}</p>}
  </div>;
}
