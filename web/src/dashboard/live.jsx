import React, {createContext, useContext, useRef, useState} from 'react';
import {api} from '../lib/api';
import {usePolling} from '../lib/hooks';
import {notify} from '../lib/alerts';
import {fulfillmentLabel, requestLabel} from '../lib/format';

const LiveContext = createContext({orders: [], requests: [], reload: () => {}, error: ''});
export const useLive = () => useContext(LiveContext);

/** Polls active orders and open table requests every 10 seconds and alerts staff about new ones. */
export function LiveProvider({children}) {
  const [state, setState] = useState({orders: [], requests: [], error: '', loaded: false});
  const seen = useRef(null);
  async function reload() {
    try {
      const [orders, requests] = await Promise.all([api('/orders?active=true'), api('/requests?active=true')]);
      const ids = new Set([...orders.map(o => `o${o.id}`), ...requests.map(r => `r${r.id}`)]);
      if (seen.current) {
        const newOrders = orders.filter(o => !seen.current.has(`o${o.id}`) && o.status === 'new');
        const newRequests = requests.filter(r => !seen.current.has(`r${r.id}`));
        if (newOrders.length) notify(`New order${newOrders.length > 1 ? 's' : ''}`, newOrders.map(o => `#${o.id} · ${fulfillmentLabel(o)}`).join(', '));
        else if (newRequests.length) notify('Table request', newRequests.map(r => `Table ${r.table_number}: ${requestLabel[r.request_type]}`).join(', '));
      }
      seen.current = ids;
      setState({orders, requests, error: '', loaded: true});
    } catch (e) {
      setState(previous => ({...previous, error: e.message}));
    }
  }
  usePolling(reload, 10000);
  const newCount = state.orders.filter(o => o.status === 'new').length + state.requests.length;
  React.useEffect(() => {
    const base = document.title.replace(/^\(\d+\) /, '');
    document.title = newCount ? `(${newCount}) ${base}` : base;
    return () => { document.title = document.title.replace(/^\(\d+\) /, ''); };
  }, [newCount]);
  return <LiveContext.Provider value={{...state, reload}}>{children}</LiveContext.Provider>;
}
