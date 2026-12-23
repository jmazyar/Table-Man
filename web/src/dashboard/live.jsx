import React, {createContext, useContext, useRef, useState} from 'react';
import {api} from '../lib/api';
import {usePolling} from '../lib/hooks';
import {notify} from '../lib/alerts';
import {fulfillmentLabel, requestLabel} from '../lib/format';

const LiveContext = createContext({orders: [], requests: [], attention: [], reload: () => {}, error: ''});
export const useLive = () => useContext(LiveContext);

/** Polls active orders, open table requests and payments to refund every 10 seconds and alerts
 * staff about new ones. */
export function LiveProvider({children}) {
  const [state, setState] = useState({orders: [], requests: [], attention: [], error: '', loaded: false});
  const seen = useRef(null);
  async function reload() {
    try {
      const [orders, requests, attention] = await Promise.all([api('/orders?active=true'), api('/requests?active=true'), api('/payments/attention').catch(() => [])]);
      const ids = new Set([...orders.map(o => `o${o.id}`), ...requests.map(r => `r${r.id}`), ...attention.map(p => `p${p.id}`)]);
      if (seen.current) {
        const newOrders = orders.filter(o => !seen.current.has(`o${o.id}`) && o.status === 'new');
        const newRequests = requests.filter(r => !seen.current.has(`r${r.id}`));
        if (newOrders.length) notify(`New order${newOrders.length > 1 ? 's' : ''}`, newOrders.map(o => `#${o.id} · ${fulfillmentLabel(o)}`).join(', '));
        else if (attention.some(p => !seen.current.has(`p${p.id}`))) notify('A payment needs a refund', 'See the top of the dashboard.');
        else if (newRequests.length) notify('Table request', newRequests.map(r => `Table ${r.table_number}: ${requestLabel[r.request_type]}`).join(', '));
      }
      seen.current = ids;
      setState({orders, requests, attention, error: '', loaded: true});
    } catch (e) {
      // When TableMan cannot be reached, the connection bar says so: the screens keep the last
      // orders and requests instead of an error, and an earlier error is cleared.
      setState(previous => ({...previous, error: e.offline ? '' : e.message}));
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
