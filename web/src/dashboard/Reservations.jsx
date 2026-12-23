import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {dayLabel, reservationStatuses, reservationStatusLabel, serviceNames, time} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useDragDrop} from '../lib/drag';
import {useConnection} from '../lib/connection';

/** Options "Table 1" … "Table N" for table pickers. */
/** How a booking's new status is confirmed. */
const statusDone = {pending: 'set back to waiting for a decision', confirmed: 'confirmed', seated: 'marked seated', no_show: 'marked as a no-show',
  declined: 'declined', cancelled: 'cancelled'};

const TableOptions = ({count}) => Array.from({length: count}, (_, i) => <option key={i} value={i + 1}>Table {i + 1}</option>);

/** Reservation book grouped by day, with status, table assignment and phone bookings. */
export default function Reservations({restaurant}) {
  const [scope, setScope] = useState('upcoming');
  const [adding, setAdding] = useState(false);
  const list = useResource(`/reservations?scope=${scope}`, {poll: 30000});
  const {busy, message, setMessage, run} = useAction();
  const {online} = useConnection();
  // Each change is confirmed in words, naming the guest; a failed one says which booking and why.
  const update = (booking, body) => {
    const who = `The booking for ${booking.guest_name}`;
    const done = body.status ? `${who} is ${statusDone[body.status] || 'changed'}.`
      : body.clear_table ? `${who} no longer has a table.` : `${who} is now at table ${body.table_number}.`;
    return run(async () => {
      try { await api(`/reservations/${booking.id}`, send('PUT', body)); }
      catch (e) { throw Error(`${who} could not be changed. ${e.message}`); }
      await list.reload();
    }, done);
  };
  // A booking dragged onto a status at the bottom takes that status; onto a table, that table.
  const {drag, source, zone, ghost} = useDragDrop((id, key) => {
    const booking = (list.data || []).find(r => r.id === id);
    const [kind, value] = key.split(':');
    if (!booking) return;
    if (kind === 'status' && booking.status !== value) update(booking, {status: value});
    if (kind === 'table' && booking.table_number !== Number(value)) update(booking, {table_number: Number(value)});
  });
  const dragged = drag && (list.data || []).find(r => r.id === drag.id);

  function addBooking(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    const date = new Date(values.starts_at);
    if (!Number.isFinite(date.getTime())) { setMessage('Choose a date and time.'); return; }
    run(async () => {
      await api('/reservations', send('POST', {...values, starts_at: date.toISOString(), party_size: Number(values.party_size),
        table_number: values.table_number ? Number(values.table_number) : null}));
      form.reset(); setAdding(false); await list.reload();
    }, `Booking added for ${values.guest_name}.`);
  }

  const groups = [];
  (list.data || []).forEach(r => {
    const day = dayLabel(r.starts_at);
    const group = groups.find(g => g.day === day);
    if (group) group.items.push(r); else groups.push({day, items: [r]});
  });
  const pending = (list.data || []).filter(r => r.status === 'pending').length;
  // Bookings at the same table whose seating times overlap. Availability counts seats, not tables,
  // so staff decide which table suits a party; this flags double assignments.
  const length = (restaurant.reservation_duration || 90) * 60000;
  const holding = (list.data || []).filter(r => r.table_number && ['pending', 'confirmed', 'seated'].includes(r.status));
  const clashes = r => holding.filter(o => o.id !== r.id && o.table_number === r.table_number
    && Math.abs(new Date(o.starts_at) - new Date(r.starts_at)) < length);

  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">GUEST REQUESTS</p><h2>Reservations</h2>
        <p>{scope === 'upcoming' ? `${pending} waiting for a decision. ${restaurant.email_enabled ? 'Guests who gave an email address are notified when you confirm or decline.' : 'Email is not set up, so guests are not notified: call or message them when you confirm or decline.'}` : 'Past reservations, newest first.'}</p></div>
      <div className="inline-controls">
        <div className="segmented" role="group" aria-label="Show">
          {['upcoming', 'past'].map(s => <button key={s} className={scope === s ? '' : 'secondary'} aria-pressed={scope === s} onClick={() => setScope(s)}>{s === 'upcoming' ? 'Upcoming' : 'Past'}</button>)}
        </div>
        <button className="secondary" onClick={() => setAdding(!adding)}>{adding ? 'Close' : 'Add booking'}</button>
      </div>
    </div>
    {(message || (online && list.error)) && <p role="alert">{message || list.error}</p>}
    {adding && <form className="card booking-form staff-booking" onSubmit={addBooking}>
      <h3>Add a booking</h3><p>For phone or walk-in bookings. It is saved as confirmed without checking availability.</p>
      <div className="form-row">
        <label>Guest name<input name="guest_name" required maxLength="120"/></label>
        <label>Phone or email<input name="contact" required minLength="3" maxLength="200"/></label>
      </div>
      <div className="form-row">
        <label>Guests<input name="party_size" type="number" min="1" max="500" defaultValue="2" required/></label>
        <label>Date and time<input name="starts_at" type="datetime-local" required/></label>
        <label>Table <span className="optional">(optional)</span><select name="table_number" defaultValue=""><option value="">Not assigned</option><TableOptions count={restaurant.tables_count}/></select></label>
      </div>
      <label>Note <span className="optional">(optional)</span><input name="note" maxLength="500"/></label>
      <button disabled={busy}>Save booking</button>
    </form>}
    {groups.length > 0 && <p className="hint">Drag a booking onto a status or a table to change it (on a touch screen, hold it first).</p>}
    {!list.data ? <p role="status">Loading reservations…</p> : groups.length ? groups.map(group => <div key={group.day} className="day-group">
      <h3>{group.day} <small>{group.items.reduce((sum, r) => sum + (['declined', 'cancelled'].includes(r.status) ? 0 : r.party_size), 0)} guests</small></h3>
      <div className="card">
        {group.items.map(r => <div className={`order reservation-${r.status}`} key={r.id}
          {...source(r.id, `${time(r.starts_at)} · ${r.guest_name} · ${r.party_size}`, `status:${r.status}`)}>
          <div>
            <strong>{time(r.starts_at)} · {r.guest_name} · {r.party_size} {r.party_size === 1 ? 'guest' : 'guests'}</strong>
            {r.external_service && <span className="source-badge">via {serviceNames[r.external_service] || r.external_service}</span>}
            {r.contact && <p>{r.contact.includes('@') ? <a href={`mailto:${r.contact}`}>{r.contact}</a> : <a href={`tel:${r.contact}`}>{r.contact}</a>}</p>}
            {r.note && <p>Note: {r.note}</p>}
            {['pending', 'confirmed', 'seated'].includes(r.status) && r.table_number && clashes(r).map(o =>
              <p key={o.id} className="clash" role="status">Table {r.table_number} is also booked at {time(o.starts_at)} for {o.guest_name}.</p>)}
          </div>
          <div className="order-controls">
            <select aria-label="Table" value={r.table_number || ''} disabled={busy} onChange={e => update(r, e.target.value ? {table_number: Number(e.target.value)} : {clear_table: true})}>
              <option value="">No table</option>
              <TableOptions count={restaurant.tables_count}/>
            </select>
            <select aria-label="Reservation status" value={r.status} disabled={busy} onChange={e => update(r, {status: e.target.value})}>
              {reservationStatuses.map(s => <option key={s} value={s}>{reservationStatusLabel[s]}</option>)}
            </select>
            {r.status === 'pending' && <div className="quick">
              <button disabled={busy} onClick={() => update(r, {status: 'confirmed'})}>Confirm</button>
              <button className="secondary" disabled={busy} onClick={() => update(r, {status: 'declined'})}>Decline</button>
            </div>}
          </div>
        </div>)}
      </div>
    </div>) : <div className="card"><p>{scope === 'upcoming' ? 'No upcoming reservations.' : 'No past reservations.'}</p></div>}
    {dragged && <div className="drop-bar booking-drop">
      <div className="drop-row">
        {(dragged.status === 'pending' ? ['confirmed', 'seated', 'declined'] : ['confirmed', 'seated', 'no_show', 'cancelled'])
          .filter(s => s !== dragged.status).map(s =>
            <div key={s} className={`drop-target${['declined', 'cancelled', 'no_show'].includes(s) ? ' danger' : ''}`} {...zone(`status:${s}`)}>{reservationStatusLabel[s]}</div>)}
      </div>
      {restaurant.tables_count > 0 && restaurant.tables_count <= 60 && <div className="drop-row tables">
        {Array.from({length: restaurant.tables_count}, (_, i) => i + 1).map(n =>
          <div key={n} className={`drop-target table${dragged.table_number === n ? ' current' : ''}`} {...zone(`table:${n}`)}>Table {n}</div>)}
      </div>}
    </div>}
    {ghost}
  </section>;
}
