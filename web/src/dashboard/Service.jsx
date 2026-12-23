import React, {useEffect} from 'react';
import {api, send} from '../lib/api';
import {minutesAgo, requestLabel, time} from '../lib/format';
import {useAction} from '../lib/hooks';
import {useLive} from './live';

/** Open table requests. `compact` is the strip at the top of the Tables screen, shown only when
 * guests are waiting. */
export default function Service({compact = false}) {
  const {requests, reload} = useLive();
  const {busy, message, setMessage, run} = useAction();
  // On the Tables screen the strip is in the way of the tables, so its message goes after a while.
  useEffect(() => {
    if (!compact || !message) return undefined;
    const timer = setTimeout(() => setMessage(''), 6000);
    return () => clearTimeout(timer);
  }, [compact, message, setMessage]);
  // Confirmed in words, naming the table; a failed one says which table and why.
  const done = request => run(async () => {
    try { await api(`/requests/${request.id}`, send('PUT', {status: 'completed'})); }
    catch (e) { throw Error(`Table ${request.table_number}'s request is still open. ${e.message}`); }
    await reload();
  }, `Table ${request.table_number}: ${(requestLabel[request.request_type] || 'service').toLowerCase().replace(' requested', '')} request done.`);
  // The strip goes away with the last request, so its message shows on its own then.
  if (compact) return requests.length > 0 ? <div className="card waiting" role="region" aria-label="Guests waiting">
    {message && <p role="status">{message}</p>}
    {requests.map(r => <div className="waiting-request" key={r.id}>
      <span><strong>Table {r.table_number}</strong> · {requestLabel[r.request_type] || r.request_type} · {minutesAgo(r.created_at)} min</span>
      <button disabled={busy} onClick={() => done(r)}>Done</button>
    </div>)}
  </div> : message ? <p className="card waiting" role="status">{message}</p> : null;
  return <section>
    <div className="sectionhead"><div><p className="eyebrow">DINING ROOM</p><h2>Service requests</h2></div><button className="secondary" onClick={reload}>Refresh</button></div>
    {message && <p role="alert">{message}</p>}
    <div className="card">
      {requests.length ? requests.map(r => <div className="order" key={r.id}>
        <div><strong>Table {r.table_number} · {requestLabel[r.request_type] || r.request_type}</strong><p>{time(r.created_at)} · waiting {minutesAgo(r.created_at)} min</p></div>
        <button className="secondary" disabled={busy} onClick={() => done(r)}>Mark done</button>
      </div>) : <p>No open service requests.</p>}
    </div>
  </section>;
}
