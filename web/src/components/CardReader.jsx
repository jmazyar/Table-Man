import React, {useRef, useState} from 'react';
import {api, send} from '../lib/api';
import {money} from '../lib/format';
import {usePolling, useResource} from '../lib/hooks';

const STORED = 'tableman_reader';

/**
 * Charges a table's bill ({table_number}) or one order ({order_id}) on a card reader of the
 * restaurant's own Stripe or SumUp account. Shows nothing when no reader is set up. With
 * `nothingDue`, only the result of the last payment stays visible.
 */
export default function CardReader({target, onPaid, nothingDue = false}) {
  const readers = useResource('/terminals');
  const [chosenId, setChosenId] = useState(() => localStorage.getItem(STORED) || '');
  const [payment, setPayment] = useState(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const reported = useRef(null);
  const list = readers.data?.readers || [];
  const reader = list.find(r => r.id === chosenId) || list[0];
  const waiting = payment?.status === 'pending';

  function update(next) {
    setPayment(next);
    if (next.status === 'paid' && reported.current !== next.id) {
      reported.current = next.id;
      setMessage(`Paid by card: ${money(next.amount, next.currency)}.`);
      onPaid?.();
    } else if (next.status === 'failed') {
      setMessage(`${next.message || 'The payment did not go through.'} You can charge again.`);
    } else if (next.status === 'cancelled') {
      setMessage('Payment cancelled.');
    }
  }

  usePolling(async () => {
    if (!waiting) return;
    try { update(await api(`/terminal-payments/${payment.id}`)); } catch { /* checked again shortly */ }
  }, 2000, [payment?.id, waiting]);

  async function act(action) {
    setBusy(true);
    try { await action(); } catch (e) { setMessage(e.message); } finally { setBusy(false); }
  }

  const charge = () => act(async () => {
    setMessage('');
    localStorage.setItem(STORED, reader.id);
    const started = await api('/terminal-payments', send('POST', {reader: reader.id, ...target}));
    setPayment(started);
  });
  const cancel = () => act(async () => update(await api(`/terminal-payments/${payment.id}/cancel`, send('POST', {}))));
  const simulate = () => act(async () => update(await api(`/terminal-payments/${payment.id}/simulate`, send('POST', {}))));

  if (!reader || (nothingDue && !waiting && !message)) return null;
  return <div className="card-reader">
    {waiting
      ? <>
        <p role="status"><strong>Waiting for the card on {reader.label}…</strong> {money(payment.amount, payment.currency)}. The guest taps, inserts or swipes the card on the reader.</p>
        <div className="guest-actions">
          {reader.simulated && reader.test_mode && reader.provider === 'stripe' && <button disabled={busy} onClick={simulate}>Simulate card tap</button>}
          <button className="secondary" disabled={busy} onClick={cancel}>Cancel</button>
        </div>
      </>
      : !nothingDue && <div className="guest-actions">
        {list.length > 1 && <select aria-label="Card reader" value={reader.id} onChange={e => setChosenId(e.target.value)}>
          {list.map(r => <option key={r.id} value={r.id}>{r.label}{r.online === false ? ' (offline)' : ''}</option>)}
        </select>}
        <button disabled={busy} onClick={charge}>{busy ? 'Starting…' : `Charge on ${reader.label}`}</button>
      </div>}
    {message && <p role="status">{message}</p>}
  </div>;
}
