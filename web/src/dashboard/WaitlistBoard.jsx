import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {minutesAgo, time} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useConnection} from '../lib/connection';

const doneLabel = {seated: 'Seated', left: 'Left'};
/** How each change is confirmed, naming the party. */
const changed = {called: (name, table) => `${name} told their table is ready${table ? ` (table ${table})` : ''}.`,
  seated: (name, table) => `${name} marked seated${table ? ` at table ${table}` : ''}.`, left: name => `${name} taken off the waitlist.`};

/**
 * Walk-in guests waiting for a table, in the order they came. "Table ready" tells the guest on
 * their phone (and by email if they gave one); then seat them or take them off the list.
 */
export default function WaitlistBoard({restaurant}) {
  const list = useResource('/waitlist', {poll: 10000});
  const [adding, setAdding] = useState(false);
  const [tables, setTables] = useState({});
  const {busy, message, run} = useAction();
  const {online} = useConnection();
  const set = (entry, status) => {
    const table = tables[entry.id] ? Number(tables[entry.id]) : null;
    return run(async () => {
      try { await api(`/waitlist/${entry.id}`, send('PUT', {status, table_number: table})); }
      catch (e) { throw Error(`Nothing changed for ${entry.guest_name}. ${e.message}`); }
      await list.reload();
    }, changed[status](entry.guest_name, table || entry.table_number));
  };

  function add(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    run(async () => {
      await api('/waitlist', send('POST', {...values, party_size: Number(values.party_size)}));
      form.reset(); setAdding(false); await list.reload();
    }, `${values.guest_name} added to the waitlist.`);
  }

  const active = list.data?.active || [];
  const waiting = active.filter(e => e.status === 'waiting').length;
  const called = active.length - waiting;
  const parties = n => `${n} ${n === 1 ? 'party' : 'parties'}`;
  const summary = (waiting || called) ? [waiting && `${parties(waiting)} waiting`, called && `${parties(called)} told their table is ready`].filter(Boolean).join(', ') + '.' : 'Nobody is waiting.';
  return <section>
    <div className="sectionhead">
      <div><p className="eyebrow">WALK-INS</p><h2>Waitlist</h2>
        <p>{summary} Guests join with the waitlist QR code at the door (<a href="#tables">Links &amp; QR</a>) and see their place in line on their phone.</p></div>
      <button className="secondary" onClick={() => setAdding(!adding)}>{adding ? 'Close' : 'Add a party'}</button>
    </div>
    {(message || (online && list.error)) && <p role="alert">{message || list.error}</p>}
    {adding && <form className="card booking-form" onSubmit={add}>
      <h3>Add a party</h3>
      <div className="form-row">
        <label>Name<input name="guest_name" required maxLength="120"/></label>
        <label>Guests<input name="party_size" type="number" min="1" max="100" defaultValue="2" required/></label>
        <label>Phone or email <span className="optional">(optional)</span><input name="contact" maxLength="200"/></label>
      </div>
      <button disabled={busy}>Add to the waitlist</button>
    </form>}
    {!list.data ? <p role="status">Loading the waitlist…</p> : <div className="waitlist-board">
      {active.map((entry, index) => <div key={entry.id} className={`card waitlist-entry ${entry.status}`}>
        <div>
          <strong>{index + 1}. {entry.guest_name} · {entry.party_size} {entry.party_size === 1 ? 'guest' : 'guests'}</strong>
          <p>Waiting {minutesAgo(entry.created_at)} min{entry.contact ? ` · ${entry.contact}` : ''}</p>
          {entry.status === 'called' && <p className="waitlist-called">Told their table is ready at {time(entry.called_at)}{entry.table_number ? ` · table ${entry.table_number}` : ''}</p>}
        </div>
        <div className="item-actions">
          <label className="visually-hidden" htmlFor={`table-${entry.id}`}>Table for {entry.guest_name}</label>
          <select id={`table-${entry.id}`} value={tables[entry.id] || entry.table_number || ''} onChange={e => setTables({...tables, [entry.id]: e.target.value})}>
            <option value="">Any table</option>
            {Array.from({length: restaurant.tables_count}, (_, i) => <option key={i} value={i + 1}>Table {i + 1}</option>)}
          </select>
          <button disabled={busy} className={entry.status === 'called' ? 'secondary' : ''} onClick={() => set(entry, 'called')}>{entry.status === 'called' ? 'Tell again' : 'Table ready'}</button>
          <button disabled={busy} className="secondary" onClick={() => set(entry, 'seated')}>Seated</button>
          <button disabled={busy} className="text danger" onClick={() => set(entry, 'left')}>Remove</button>
        </div>
      </div>)}
      {list.data.done.length > 0 && <details className="card">
        <summary>Earlier today ({list.data.done.length})</summary>
        <ul className="waitlist-done">{list.data.done.map(entry => <li key={entry.id}>
          {entry.guest_name} · {entry.party_size} · {doneLabel[entry.status] || entry.status}{entry.table_number ? ` at table ${entry.table_number}` : ''}
        </li>)}</ul>
      </details>}
    </div>}
  </section>;
}
