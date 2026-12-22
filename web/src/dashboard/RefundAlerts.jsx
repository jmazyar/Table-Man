import React from 'react';
import {api, send} from '../lib/api';
import {money} from '../lib/format';
import {useAction} from '../lib/hooks';
import {useLive} from './live';

const NAMES = {stripe: 'Stripe', mollie: 'Mollie', paypal: 'PayPal', razorpay: 'Razorpay', mercadopago: 'Mercado Pago', paystack: 'Paystack', sumup: 'SumUp'};

/** What happened, in a sentence: "Order #42 was paid after it was cancelled". */
function what(p) {
  const subject = p.order_id ? `Order #${p.order_id}` : p.table_number ? `The bill of table ${p.table_number}` : 'A bill';
  if (p.reason === 'paid_after_cancel') return `${subject} was paid online after it was cancelled.`;
  if (p.reason === 'paid_twice') return `${subject} was paid twice.`;
  return `${subject} was paid more than was left to pay.`;
}

/** How to give the money back. */
function how(p) {
  if (p.provider === 'cash') return 'Give it back in cash.';
  if (p.provider === 'bank') return 'Send it back by bank transfer.';
  const name = NAMES[p.provider] || p.provider;
  return `Refund it in your ${name} dashboard; the payment reference is ${p.reference}.`;
}

/** Payments to give back, on every tab until someone marks them handled. */
export default function RefundAlerts({canResolve}) {
  const live = useLive();
  const action = useAction();
  if (!live.attention.length) return null;
  return <div className="card refund-alerts" role="alert">
    <h3>{live.attention.length === 1 ? 'A payment needs a refund' : `${live.attention.length} payments need a refund`}</h3>
    <ul>
      {live.attention.map(p => <li key={p.id}>
        <div><strong>{what(p)} Refund {money(p.refund, p.currency)}.</strong><small>{how(p)}</small></div>
        {canResolve
          ? <button type="button" disabled={action.busy} onClick={() => action.run(async () => { await api(`/payments/attention/${p.id}/resolve`, send('POST', {})); await live.reload(); })}>Refunded</button>
          : <small>A manager marks it refunded.</small>}
      </li>)}
    </ul>
    {action.message && <p role="alert">{action.message}</p>}
  </div>;
}
