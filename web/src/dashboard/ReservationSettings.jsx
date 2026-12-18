import React, {useEffect, useState} from 'react';
import {api, send} from '../lib/api';
import {weekdays} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';

/** Time zone, opening hours and reservation rules used for guest availability. */
export default function ReservationSettings() {
  const settings = useResource('/reservation-settings');
  const zones = useResource('/timezones');
  const [form, setForm] = useState(null);
  const {busy, message, setMessage, run} = useAction();
  useEffect(() => {
    if (settings.data && !form) setForm({...settings.data, capacity: settings.data.capacity ?? '', hours: settings.data.hours.map(h => ({...h}))});
  }, [settings.data]);
  if (!form) return <div className="card settings"><p role="status">{settings.error || 'Loading reservation settings…'}</p></div>;

  const set = changes => setForm({...form, ...changes});
  const setHour = (index, changes) => set({hours: form.hours.map((h, i) => i === index ? {...h, ...changes} : h)});
  const addHours = weekday => set({hours: [...form.hours, {weekday, opens: '12:00', closes: '22:00'}]});
  const removeHours = index => set({hours: form.hours.filter((_, i) => i !== index)});
  const copyMonday = () => {
    const monday = form.hours.filter(h => h.weekday === 1);
    if (!monday.length) { setMessage('Add Monday hours first.'); return; }
    set({hours: [1, 2, 3, 4, 5, 6, 7].flatMap(day => monday.map(h => ({...h, weekday: day})))});
  };
  const detectZone = () => set({timezone: Intl.DateTimeFormat().resolvedOptions().timeZone});

  function submit(event) {
    event.preventDefault();
    run(async () => {
      await api('/reservation-settings', send('PUT', {
        timezone: form.timezone, duration_minutes: Number(form.duration_minutes), auto_confirm: form.auto_confirm,
        capacity: form.capacity === '' ? null : Number(form.capacity), hours: form.hours,
      }));
      await settings.reload();
    }, 'Reservation settings saved.');
  }

  return <form className="card settings" onSubmit={submit}>
    <h3>Opening hours and reservations</h3>
    <p>Guests can book times inside your opening hours when enough seats are free. Without opening hours, guests can request any time and you decide.</p>
    <label>Time zone
      <div className="input-with-button">
        <select value={form.timezone} onChange={e => set({timezone: e.target.value})}>
          {!(zones.data || []).includes(form.timezone) && <option value={form.timezone}>{form.timezone}</option>}
          {(zones.data || []).map(zone => <option key={zone}>{zone}</option>)}
        </select>
        <button type="button" className="secondary" onClick={detectZone}>Use this device</button>
      </div>
    </label>
    <div className="form-row">
      <label>Seating time (minutes)<input type="number" min="15" max="480" step="15" required value={form.duration_minutes} onChange={e => set({duration_minutes: e.target.value})}/></label>
      <label>Seats for reservations<input type="number" min="1" max="5000" value={form.capacity} placeholder={`${form.default_capacity} (4 per table)`} onChange={e => set({capacity: e.target.value})}/></label>
    </div>
    <label className="delivery-toggle"><input type="checkbox" checked={form.auto_confirm} onChange={e => set({auto_confirm: e.target.checked})}/> Confirm available bookings automatically</label>
    <small>Availability counts seats, not individual tables: a large party may fit the seat count but not one table. Leave automatic confirmation off to check each request yourself.</small>
    <fieldset className="payment-settings hours">
      <legend>Opening hours</legend>
      {weekdays.map((name, index) => {
        const day = index + 1;
        const rows = form.hours.map((h, i) => ({...h, i})).filter(h => h.weekday === day);
        return <div className="hours-day" key={day}>
          <strong>{name}</strong>
          <div>
            {rows.length ? rows.map(h => <div className="hours-row" key={h.i}>
              <input type="time" aria-label={`${name} opens`} required value={h.opens} onChange={e => setHour(h.i, {opens: e.target.value})}/>
              <span>to</span>
              <input type="time" aria-label={`${name} closes`} required value={h.closes} onChange={e => setHour(h.i, {closes: e.target.value})}/>
              <button type="button" className="text" aria-label={`Remove ${name} hours`} onClick={() => removeHours(h.i)}>×</button>
            </div>) : <small>Closed</small>}
            <button type="button" className="text" onClick={() => addHours(day)}>+ Add hours</button>
          </div>
        </div>;
      })}
      <button type="button" className="secondary" onClick={copyMonday}>Copy Monday to every day</button>
    </fieldset>
    <p role="status">{message}</p>
    <button disabled={busy}>Save reservation settings</button>
  </form>;
}
