import {useEffect, useState} from 'react';

// Whether this device reaches TableMan, from the API calls it makes anyway (lib/api.js reports
// each one): no extra requests. A call that never got an answer, or a gateway error from a proxy
// or tunnel in between, counts as not reached; any answer from TableMan itself, even an error
// about the form, counts as reached.

let state = {online: true, lastOk: Date.now(), since: null};
const listeners = new Set();

function set(next) {
  state = next;
  listeners.forEach(listener => listener(state));
}

/** Called by lib/api.js after every request. */
export function reportConnection(reached) {
  if (reached) {
    // Screens re-render only when the connection is lost or back: while it stays up, the time of
    // the last answer is kept quietly, for the bar to show once it is lost.
    if (state.online) state.lastOk = Date.now();
    else set({online: true, lastOk: Date.now(), since: null});
  } else if (state.online) {
    set({...state, online: false, since: Date.now()});
  }
}

/** The connection, kept up to date in a component: {online, lastOk (time of the last answer), since
 * (when it was lost, or null)}. The device's own network going away counts too. */
export function useConnection() {
  const [current, setCurrent] = useState(state);
  useEffect(() => {
    listeners.add(setCurrent);
    const offline = () => reportConnection(false);
    window.addEventListener('offline', offline);
    setCurrent(state);
    return () => { listeners.delete(setCurrent); window.removeEventListener('offline', offline); };
  }, []);
  return current;
}

/** A new code for an order, sent with it so that sending it again cannot make a second order.
 * Not crypto.randomUUID: it needs a secure address, which a tablet on the Wi-Fi often does not have. */
export function requestId() {
  return Array.from(crypto.getRandomValues(new Uint8Array(12)), b => b.toString(16).padStart(2, '0')).join('');
}
