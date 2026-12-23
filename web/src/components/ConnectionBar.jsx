import React, {useEffect, useRef, useState} from 'react';
import {api} from '../lib/api';
import {useConnection} from '../lib/connection';
import '../styles/connection.css';

/** "2 min ago", "just now": how long ago the last answer from TableMan came. */
function ago(at, now) {
  const minutes = Math.floor((now - at) / 60000);
  if (minutes < 1) return 'less than a minute ago';
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  return `${hours} ${hours === 1 ? 'hour' : 'hours'} ago`;
}

/** A bar at the top of the screen while this device cannot reach TableMan, and a short "Connected
 * again" when it can. The screens keep showing what they last had, so staff know it may be out of
 * date. Nothing is shown while all is well. */
export default function ConnectionBar() {
  const {online, lastOk} = useConnection();
  const [back, setBack] = useState(false);
  const [now, setNow] = useState(Date.now());
  const [trying, setTrying] = useState(false);
  const wasOnline = useRef(online);

  useEffect(() => {
    if (online && !wasOnline.current) {
      setBack(true);
      const timer = setTimeout(() => setBack(false), 3000);
      wasOnline.current = online;
      return () => clearTimeout(timer);
    }
    wasOnline.current = online;
    if (!online) setBack(false);
  }, [online]);

  // While offline the "last update" time ticks on its own: no request is needed for that.
  useEffect(() => {
    if (online) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 15000);
    return () => clearInterval(timer);
  }, [online]);

  async function tryNow() {
    setTrying(true);
    // Any answer from TableMan, even a refusal, counts as reached (lib/connection.js), so a cheap
    // request is enough; the screens' own refreshes then bring their data up to date.
    try { await api('/me'); } catch { /* The bar stays and says so. */ }
    finally { setTrying(false); setNow(Date.now()); }
  }

  // One live region that stays on the page, so screen readers announce what changes inside it.
  return <div className="connection-live" role="status" aria-live="polite">
    {!online ? <div className="connection-bar offline">
      <span><strong>Cannot reach TableMan</strong> · trying again…</span>
      <small>Last update {ago(lastOk, now)}. What you see may be out of date.</small>
      <button type="button" className="secondary" disabled={trying} onClick={tryNow}>{trying ? 'Trying…' : 'Try now'}</button>
    </div> : back && <div className="connection-bar back"><strong>Connected again</strong></div>}
  </div>;
}
