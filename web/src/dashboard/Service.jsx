import React from 'react';
import {api, send} from '../lib/api';
import {minutesAgo, requestLabel, time} from '../lib/format';
import {useAction} from '../lib/hooks';
import {useLive} from './live';

export default function Service() {
  const {requests, reload} = useLive();
  const {busy, message, run} = useAction();
  const done = id => run(async () => { await api(`/requests/${id}`, send('PUT', {status: 'completed'})); await reload(); });
  return <section>
    <div className="sectionhead"><div><p className="eyebrow">DINING ROOM</p><h2>Service requests</h2></div><button className="secondary" onClick={reload}>Refresh</button></div>
    {message && <p role="alert">{message}</p>}
    <div className="card">
      {requests.length ? requests.map(r => <div className="order" key={r.id}>
        <div><strong>Table {r.table_number} · {requestLabel[r.request_type] || r.request_type}</strong><p>{time(r.created_at)} · waiting {minutesAgo(r.created_at)} min</p></div>
        <button className="secondary" disabled={busy} onClick={() => done(r.id)}>Mark done</button>
      </div>) : <p>No open service requests.</p>}
    </div>
  </section>;
}
