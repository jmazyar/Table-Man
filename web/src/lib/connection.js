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
    if (!state.online || Date.now() - state.lastOk > 1000) set({online: true, lastOk: Date.now(), since: null});
  } else if (state.online) {
    set({...state, online: false, since: Date.now()});
  }
}

/** The current connection: {online, lastOk (time of the last answer), since (when it was lost, or null)}. */
export const connection = () => state;

/** The connection, kept up to date in a component. The device's own network going away counts too. */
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

/** A new code for an order, sent with it so that sending it again cannot make a second order. */
export function requestId() {
  return crypto.randomUUID?.() || `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;
}
