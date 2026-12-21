import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {useAction} from '../lib/hooks';

/**
 * A private calendar address with the restaurant's bookings, for Google Calendar, Apple Calendar
 * or Outlook: the team sees bookings on their own phones, for free.
 */
export default function BookingCalendar() {
  const [link, setLink] = useState(null);
  const action = useAction();
  const show = () => action.run(async () => setLink(await api('/reservations/calendar')));
  const copy = () => navigator.clipboard?.writeText(link.url).then(() => action.setMessage('Address copied.'), () => {});
  async function replace() {
    if (!await ask('Make a new calendar address? Calendars subscribed to the old one stop updating.', {action: 'Make a new address'})) return;
    action.run(async () => setLink(await api('/reservations/calendar', send('POST', {}))), 'New address made.');
  }
  return <div className="card settings">
    <h3>Bookings in your calendar</h3>
    <p>Subscribe to your bookings in Google Calendar, Apple Calendar or Outlook, and see them on your phone. New bookings
      appear there within a few hours, depending on the calendar app.</p>
    {link ? <>
      <label>Calendar address<input readOnly value={link.url} onFocus={e => e.target.select()}/></label>
      <p><small>{link.online
        ? 'In Google Calendar: Other calendars → + → From URL, and paste the address.'
        : 'This address works on this network. Google Calendar fetches it over the internet, so it needs the online link turned on in the TableMan window; Apple Calendar on a phone in the restaurant works without.'}
        {' '}Anyone with the address can see your bookings, with guests' names and contacts.</small></p>
      <div className="guest-actions">
        <button type="button" className="secondary" onClick={copy}>Copy address</button>
        <button type="button" className="text" disabled={action.busy} onClick={replace}>Make a new address</button>
      </div>
    </> : <button type="button" className="secondary" disabled={action.busy} onClick={show}>Show the calendar address</button>}
    {action.message && <p role="status">{action.message}</p>}
  </div>;
}
