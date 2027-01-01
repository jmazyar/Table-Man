/**
 * The checkout screen and card readers: bills, split bills, simulated payments and receipts (checkout.rs,
 * terminals.rs). Payments go through a few seconds after they start.
 */
import {bad, Fail, int, invalid, iso, MINUTE, missing, OK, token, trimmed} from './util.js';
import {db, nextId, photos, r, save} from './state.js';

const DEMO_READER = {id: 'stripe:demo', provider: 'stripe', label: 'Counter reader', online: true, simulated: false, test_mode: true};
const PAID_AFTER_MS = 6000;
const CHECKOUT_METHODS = [
  ['card', 'Card', 'reader', [], 'Tap, insert or swipe your card, phone or watch on the card reader.'],
  ['bank:epc', 'Bank transfer', 'transfer', ['EUR'], 'Scan this code in your banking app. The account, amount and reference are filled in.'],
  ['bank:paynow', 'PayNow', 'transfer', ['SGD'], "Scan this code with PayLah!, your bank's app or any PayNow app."],
  ['bank:upi', 'UPI', 'transfer', ['INR'], "Scan this code with any UPI app: Google Pay, PhonePe, Paytm or your bank's app."],
  ['bank:pix', 'Pix', 'transfer', ['BRL'], "Scan this code with your bank's app to pay with Pix."],
  ['bank:promptpay', 'PromptPay', 'transfer', ['THB'], 'Scan this code with your banking app to pay with PromptPay.'],
  ['bank:swiss', 'QR-bill', 'transfer', ['CHF'], 'Scan this code with your banking app. The account, amount and reference are filled in.'],
  ['bank:duitnow', 'DuitNow QR', 'transfer', ['MYR'], "Scan this code with your banking app, Touch 'n Go or any DuitNow app."],
  ['bank:qris', 'QRIS', 'transfer', ['IDR'], 'Scan this code with your banking app, GoPay, OVO, DANA or any QRIS app.'],
  ['bank:vietqr', 'VietQR', 'transfer', ['VND'], 'Scan this code with your banking app. The account, amount and reference are filled in.'],
  ['stripe:wechat_pay', 'WeChat Pay', 'scan', ['AUD', 'CAD', 'CHF', 'CNY', 'EUR', 'GBP', 'HKD', 'SGD', 'USD'], 'Open WeChat, tap + and Scan, and scan this code.'],
  ['stripe:alipay', 'Alipay', 'phone', ['AUD', 'CAD', 'CNY', 'EUR', 'GBP', 'HKD', 'SGD', 'USD'], "Scan this code with your phone's camera; the page that opens continues in Alipay."],
  ['stripe:paynow', 'PayNow · PayLah!', 'scan', ['SGD'], "Scan this code with PayLah!, your bank's app or any PayNow app."],
  ['stripe:grabpay', 'GrabPay', 'phone', ['SGD'], ''],
  ['stripe:ideal', 'iDEAL', 'phone', ['EUR'], ''],
  ['stripe:bancontact', 'Bancontact', 'phone', ['EUR'], ''],
  ['stripe:twint', 'TWINT', 'phone', ['CHF'], ''],
  ['stripe:klarna', 'Klarna', 'phone', ['AUD', 'CAD', 'CHF', 'EUR', 'GBP', 'USD'], ''],
  ['razorpay:link', 'UPI · cards · net banking', 'phone', ['INR'], "Scan this code with your phone's camera and pay with UPI (Google Pay, PhonePe, Paytm), a card or net banking."],
  ['mercadopago:checkout', 'Mercado Pago', 'phone', ['ARS', 'BRL', 'COP', 'MXN', 'PEN'], ''],
  ['paystack:checkout', 'Card, bank or mobile money', 'phone', ['GHS', 'KES', 'NGN', 'ZAR'], ''],
  ['paypal:paypal', 'PayPal', 'phone', ['AUD', 'BRL', 'CAD', 'CHF', 'EUR', 'GBP', 'HKD', 'MXN', 'SGD', 'USD'], ''],
  ['stripe:card', 'Card on your phone', 'phone', [], "Scan this code with your phone's camera and pay with a card, Apple Pay or Google Pay."],
  ['cash', 'Cash', 'cash', [], 'Please pay at the counter. A member of staff confirms it here.'],
];
const PHONE_HINT = "Scan this code with your phone's camera and pay on the page that opens.";

const BANK_SCHEMES = {EUR: 'epc', CHF: 'swiss', SGD: 'paynow', INR: 'upi', BRL: 'pix', THB: 'promptpay', MYR: 'duitnow', IDR: 'qris', VND: 'vietqr'};
/** Paid in whole units: cash and bank codes only, as in util.rs. */
const WHOLE_UNITS = ['IDR', 'VND'];
const staffConfirmed = method => method === 'cash' || method?.startsWith('bank:');

function checkoutView() {
  const hidden = db.checkoutHidden || [];
  const scheme = BANK_SCHEMES[r().currency] || null;
  const bank = db.bank?.scheme === scheme ? db.bank : null;
  const methods = CHECKOUT_METHODS.filter(([id, , kind, currencies]) => (!currencies.length || currencies.includes(r().currency)) && (kind !== 'transfer' || (bank && id === `bank:${scheme}`))
    && (['cash', 'transfer'].includes(kind) || !WHOLE_UNITS.includes(r().currency)))
    .map(([id, label, kind, , hint]) => ({id, label, kind, hint: hint || PHONE_HINT, hidden: hidden.includes(id)}));
  return {currency: r().currency, methods, receipt_printer: null, kitchen_printer: null, tips_enabled: Boolean(r().tips_enabled), bank_scheme: scheme, bank: db.bank || null};
}

/** A receipt's tax, as checkout.rs works it out: exact when added on top, except for an equal share. */
function taxOf(items, p, tip, rate) {
  const added = items.length > 0 && items.every(item => item.net != null);
  const equal = Boolean(p.split?.people) || (!p.split && items.reduce((sum, item) => sum + item.price, 0) !== p.amount - tip);
  const amount = added && !equal ? items.reduce((sum, item) => sum + item.price - item.net, 0) : includedTax(p.amount - tip, rate);
  return {label: r().tax_label || 'Tax', rate, amount, added};
}

/** The demo's included tax, as checkout.rs works it out. */
export const includedTax = (amount, rate) => rate > 0 ? Math.floor((amount * rate * 2 + 10000 + rate) / (2 * (10000 + rate))) : 0;

/** An open bill's tax and bank transfer code, as checkout.rs adds them. */
function billExtras(orders, title) {
  const items = orders.flatMap(o => o.items);
  const billTotal = orders.reduce((sum, o) => sum + o.total, 0);
  const rate = r().tax_rate || 0;
  const added = items.length > 0 && items.every(item => item.net != null);
  const tax = rate > 0 ? {label: r().tax_label || 'Tax', rate, added,
    amount: added ? items.reduce((sum, item) => sum + item.price - item.net, 0) : includedTax(billTotal, rate)} : null;
  const total = left(orders);
  const transfer = checkoutView().methods.some(m => m.kind === 'transfer' && !m.hidden);
  const reference = orders.length ? `TB${orders[0].id}` : '';
  const code = transfer && total > 0 && db.bank?.scheme === 'epc'
    ? `BCD\n002\n1\nSCT\n\n${db.bank.name || ''}\n${db.bank.iban || ''}\nEUR${(total / 100).toFixed(2)}\n\n\n${reference} ${title}` : null;
  return {tax, restaurant: r().name, bank_code: code, bank_reference: code ? reference : null};
}

export const fromKiosk = o => ['kiosk', 'self_checkout'].includes(o.source);

/** Unpaid orders of a table or one order; an order from the kiosk also while it waits for its payment. */
function owing(table, order) {
  return db.orders.filter(o => o.status !== 'cancelled' && (o.status !== 'awaiting_payment' || fromKiosk(o)) && o.payment_status === 'unpaid'
    && (table != null ? o.table_number === table : o.id === order)).sort((a, b) => a.id - b.id);
}

/** Bill lines; an open bill's lines also list items guests sharing them paid part of. */
function lines(items, open = false) {
  const list = [];
  items.forEach(item => {
    let line = list.find(l => l.name === item.name && l.price === item.price);
    if (line) { line.count += 1; line.paid += item.paid ? 1 : 0; }
    else list.push(line = {name: item.name, price: item.price, ...(item.net != null ? {net: item.net} : {}), count: 1, paid: item.paid ? 1 : 0});
    if (open && !item.paid && item.shared) (line.shared ||= []).push({of: item.shared.of, left: item.shared.of - item.shared.count, owed: owed(item)});
  });
  return list;
}

// Split bills, as checkout.rs splits them.
const left = orders => orders.reduce((sum, o) => sum + o.total - (o.paid_part || 0), 0);
/** What is still owed on an item: its price, less what guests sharing it already paid. */
const owed = item => item.price - (item.shared?.paid || 0);
const byItem = orders => orders.every(o => (o.paid_part || 0) === o.items.reduce((sum, i) => sum + (i.paid ? i.price : i.price - owed(i)), 0));
/** One guest's part when the table said who had what, as checkout.rs shares_part works it out. */
function sharesPart(orders, picks) {
  if (!byItem(orders)) throw bad('This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest.');
  const taken = [];
  for (const pick of picks) {
    const of = int(pick.of) ?? 1, count = int(pick.count) ?? 1;
    if (!(of >= 1 && of <= 50 && count >= 1 && count <= 500)) throw invalid();
    for (let n = 0; n < count; n++) {
      const units = orders.flatMap(o => o.items.map((item, index) => ({o, index, item})))
        .filter(({o, index, item}) => !item.paid && item.name === pick.name && item.price === pick.price && !taken.some(s => s.order === o.id && s.index === index));
      const found = (of > 1 && units.find(({item}) => item.shared?.of === of && item.shared.count < of)) || units.find(({item}) => !item.shared);
      if (!found) throw bad('Some of these items are already paid. Please choose again.');
      const guestsLeft = of - (found.item.shared?.count || 0);
      taken.push({order: found.o.id, index: found.index, of, amount: Math.ceil(owed(found.item) / guestsLeft)});
    }
  }
  const amount = taken.reduce((sum, s) => sum + s.amount, 0);
  if (!taken.length || amount <= 0) throw bad('Choose what you are paying for.');
  return {amount, split: {shares: taken}};
}

/** The amount to pay and what it covers, as checkout.rs part works it out: the whole bill, an equal share, or chosen items. */
function splitPart(orders, people, picks, shares) {
  const chosen = Array.isArray(picks);
  if (Array.isArray(shares)) {
    if (people != null || chosen) throw invalid();
    return sharesPart(orders, shares);
  }
  if (Number.isNaN(people) || (people != null && chosen)) throw invalid();
  if (people != null && people !== 1) {
    if (!(people >= 2 && people <= 50)) throw bad('Split the bill among 2 to 50 people.');
    // Rounded up, so the last guest never owes a cent more than the others.
    return {amount: Math.ceil(left(orders) / people), split: {people}};
  }
  if (!chosen) return {amount: left(orders), split: null};
  if (!byItem(orders)) throw bad('This bill is being split equally, so it can no longer be split by item. Pay an equal share or the rest.');
  const taken = [];
  let amount = 0;
  for (const pick of picks) {
    let count = int(pick.count) ?? 0;
    if (!(count >= 0 && count <= 500)) throw invalid();
    // Whole items first, then ones others shared part of.
    [false, true].forEach(shared => orders.forEach(o => o.items.forEach((item, index) => {
      if (count > 0 && !item.paid && Boolean(item.shared) === shared && item.name === pick.name && item.price === pick.price && !taken.some(([id, i]) => id === o.id && i === index)) {
        taken.push([o.id, index]); amount += owed(item); count -= 1;
      }
    })));
    if (count > 0) throw bad('Some of these items are already paid. Please choose again.');
  }
  if (!taken.length || amount <= 0) throw bad('Choose what you are paying for.');
  return {amount, split: {items: taken}};
}

function paymentView(p) {
  if (p.status === 'pending' && !staffConfirmed(p.method) && Date.now() - p.started > PAID_AFTER_MS) payDemo(p);
  const {id, status, message, amount, tip = 0, currency, provider, reader, method, qr, receipt_token, table_number, order_id, split = null} = p;
  return {id, status, message, amount, tip, currency, provider, reader, method, qr, receipt_token, table_number, order_id, split};
}

/** An order's status once paid, as terminals.rs sets it: a kiosk order goes to the kitchen. */
const paidStatus = o => o.status === 'ready' ? 'completed' : o.status !== 'awaiting_payment' ? o.status : o.source === 'self_checkout' ? 'completed' : 'new';


function payDemo(p) {
  const now = iso(Date.now());
  const paidWith = p.method === 'card' ? 'card' : p.method === 'cash' ? 'cash' : p.method.startsWith('bank:') ? 'transfer' : 'online';
  const open = db.orders.filter(o => p.order_ids.includes(o.id) && o.payment_status === 'unpaid').sort((a, b) => a.id - b.id);
  if (p.split?.items) p.split.items.forEach(([id, index]) => {
    const o = open.find(order => order.id === id), item = o?.items[index];
    if (item && !item.paid) { o.paid_part = (o.paid_part || 0) + owed(item); item.paid = true; }
  });
  else if (p.split?.shares) p.split.shares.forEach(share => {
    const o = open.find(order => order.id === share.order), item = o?.items[share.index];
    if (!item || item.paid) return;
    const cost = Math.min(share.amount, owed(item));
    if (share.of > 1) {
      item.shared = {of: share.of, count: (item.shared?.count || 0) + 1, paid: (item.shared?.paid || 0) + cost};
      if (item.shared.count >= share.of || item.shared.paid >= item.price) item.paid = true;
    } else item.paid = true;
    o.paid_part = (o.paid_part || 0) + cost;
  });
  else if (p.split?.people) {
    let rest = p.amount - (p.tip || 0);
    open.forEach(o => { const share = Math.max(0, Math.min(rest, o.total - (o.paid_part || 0))); o.paid_part = (o.paid_part || 0) + share; rest -= share; });
  }
  open.filter(o => !p.split || (o.paid_part || 0) >= o.total)
    .forEach(o => Object.assign(o, {payment_status: 'paid', payment_method: paidWith, paid_at: now, updated_at: now, status: paidStatus(o)}));
  if (p.table_number != null && !owing(p.table_number, null).length) {
    db.requests.filter(q => q.table_number === p.table_number && q.status === 'new').forEach(q => Object.assign(q, {status: 'completed', completed_at: now}));
    db.tables[p.table_number] = 'cleaning';
  }
  Object.assign(p, {status: 'paid', paid: Date.now()});
  save();
}

function findPayment(id) {
  const p = (db.payments || []).find(entry => entry.id === id);
  if (!p) throw missing('Payment not found');
  return p;
}

export const checkoutRoutes = [
  ['GET', /^\/terminals$/, () => ({readers: [DEMO_READER], problems: []})],
  ['GET', /^\/payments\/attention$/, () => []],
  ['GET', /^\/payments$/, () => ({providers: ['stripe', 'mollie', 'paypal', 'razorpay', 'mercadopago', 'paystack', 'sumup'].map(provider => ({provider, connected: false, online_enabled: false}))})],
  ['PUT', /^\/payments\/(stripe|mollie|paypal|razorpay|mercadopago|paystack|sumup)$/, () => { throw bad('Online payments work in TableMan on your own computer, not in this demo.'); }],
  ['GET', /^\/checkout$/, () => checkoutView()],
  ['PUT', /^\/checkout$/, (m, body) => {
    if (body.receipt_printer || body.kitchen_printer) throw bad('Printers work in TableMan on your own computer, not in this demo.');
    if (body.bank) {
      const scheme = BANK_SCHEMES[r().currency];
      if (!scheme) throw bad('TableMan has no bank payment codes for this currency yet.');
      db.bank = Object.keys(body.bank).length ? {...body.bank, scheme} : null;
    }
    if (Array.isArray(body.hidden)) db.checkoutHidden = body.hidden.filter(id => CHECKOUT_METHODS.some(([known]) => known === id));
    return checkoutView();
  }],
  ['GET', /^\/checkout\/bill$/, (m, body, query) => {
    const table = int(query.get('table')), order = int(query.get('order'));
    if ((table == null) === (order == null) || Number.isNaN(table) || Number.isNaN(order)) throw invalid();
    const orders = owing(table, order);
    return {title: table != null ? `Table ${table}` : `Order #${order}`, table_number: table, order_id: order, orders: orders.length,
      lines: lines(orders.flatMap(o => o.items), true), total: left(orders), paid: orders.reduce((sum, o) => sum + (o.paid_part || 0), 0),
      bill_total: orders.reduce((sum, o) => sum + o.total, 0), by_item: byItem(orders), currency: orders[0]?.currency || r().currency,
      ...billExtras(orders, table != null ? `Table ${table}` : `Order #${order}`)};
  }],
  ['POST', /^\/checkout\/bill\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],
  ['POST', /^\/checkout\/unlock$/, (m, body) => {
    if (!trimmed(body.password)) throw bad('Wrong password.');
    return OK;
  }],
  ['POST', /^\/terminal-payments$/, (m, body) => {
    const table = int(body.table_number), order = int(body.order_id);
    const orders = owing(table, order);
    if (!orders.length) throw bad('Nothing to pay: there are no unpaid orders.');
    const method = body.reader ? 'card' : body.method;
    const known = CHECKOUT_METHODS.find(([id]) => id === method);
    if (!known) throw bad('Unknown payment method');
    const currency = orders[0].currency;
    if (WHOLE_UNITS.includes(currency) && !['cash', 'transfer'].includes(known[2])) throw bad(`Payments in ${currency} are taken in cash or with a bank code.`);
    db.payments ||= [];
    const {amount: part, split} = splitPart(orders, int(body.people), body.items, body.shares);
    const tip = int(body.tip) || 0;
    if (tip < 0 || tip > part) throw bad('The tip cannot be more than the bill.');
    const amount = part + tip;
    if (db.payments.some(other => other.status === 'pending' && (split || other.split) && other.order_ids.some(id => orders.some(o => o.id === id)))) {
      throw new Fail(409, 'Another payment for this bill is in progress. Finish or cancel it first.');
    }
    // A reader takes one payment at a time (terminals.rs): one started in the last two minutes that has not gone through.
    if (body.reader && db.payments.filter(other => other.reader === body.reader && other.status === 'pending' && Date.now() - other.started < 2 * MINUTE)
      .some(other => paymentView(other).status === 'pending')) throw new Fail(409, 'This reader is already taking a payment. Finish or cancel it first.');
    const id = nextId();
    const qr = known[2] === 'transfer' ? `BCD\n002\n1\nSCT\n\n${db.bank?.name || ''}\n${db.bank?.iban || ''}\nEUR${(amount / 100).toFixed(2)}\n\n\nTM${id}`
      : ['scan', 'phone'].includes(known[2]) ? `https://example.com/tableman-demo-payment/${method}` : null;
    const p = {id, status: 'pending', message: null, amount, tip, split, currency,
      provider: method === 'cash' ? 'cash' : method.split(':')[0], reader: body.reader || null, method, receipt_token: token(), started: Date.now(), qr,
      table_number: table, order_id: order, order_ids: orders.map(o => o.id)};
    db.payments.push(p);
    return paymentView(p);
  }],
  ['GET', /^\/terminal-payments\/(\d+)$/, m => paymentView(findPayment(Number(m[1])))],
  ['POST', /^\/terminal-payments\/(\d+)\/cancel$/, m => {
    const p = findPayment(Number(m[1]));
    if (p.status === 'pending') Object.assign(p, {status: 'cancelled', message: 'Cancelled.'});
    return paymentView(p);
  }],
  ['POST', /^\/terminal-payments\/(\d+)\/cash$/, (m, body) => {
    const p = findPayment(Number(m[1]));
    if (!trimmed(body.password)) throw bad('Wrong password.');
    if (p.status === 'pending') payDemo(p);
    return paymentView(p);
  }],
  ['POST', /^\/terminal-payments\/(\d+)\/simulate$/, m => { const p = findPayment(Number(m[1])); if (p.status === 'pending') payDemo(p); return paymentView(p); }],
  ['POST', /^\/terminal-payments\/(\d+)\/print$/, () => { throw bad('Receipt printers work in TableMan on your own computer, not in this demo.'); }],
  ['GET', /^\/receipts\/([^/]+)$/, m => {
    const p = (db.payments || []).find(entry => entry.receipt_token === m[1]);
    if (!p) throw missing('Receipt not found');
    paymentView(p);
    const paidAt = p.paid || p.started;
    const orders = db.orders.filter(o => p.order_ids.includes(o.id));
    const items = orders.flatMap(o => o.items.map((item, index) => ({...item, order: o.id, index})))
      .filter(item => p.split?.items ? p.split.items.some(([id, i]) => id === item.order && i === item.index)
        : p.split?.shares ? p.split.shares.some(s => s.order === item.order && s.index === item.index) : !(p.split == null && item.paid))
      .map(item => {
        // Their part of a shared item: "Pizza (1/3)" at what they paid for it.
        const share = p.split?.shares?.find(s => s.order === item.order && s.index === item.index);
        if (!share || share.of < 2) return {...item, paid: false};
        const net = item.net != null ? {net: Math.round(item.net * share.amount / Math.max(1, item.price))} : {};
        return {...item, ...net, name: `${item.name} (1/${share.of})`, price: share.amount, paid: false};
      });
    const sum = items.reduce((total, item) => total + item.price, 0);
    const tip = p.tip || 0, rate = r().tax_rate || 0;
    return {number: p.id, status: p.status, restaurant: {name: r().name, address: r().address || null, phone: r().phone || null, review_url: r().google_review_url || null,
      hero_style: r().hero_style, brand_color: r().brand_color || null, brand_mode: r().brand_mode || null, logo_url: photos.logo || null},
      table_number: p.table_number, order_id: p.order_id, lines: lines(items),
      split: p.split?.people || (!p.split && sum !== p.amount - tip) ? 'equal' : p.split?.items || p.split?.shares ? 'items' : null, bill_total: orders.reduce((total, o) => total + o.total, 0),
      amount: p.amount, tip, tax: rate ? taxOf(items, p, tip, rate) : null, currency: p.currency, method: CHECKOUT_METHODS.find(([id]) => id === p.method)?.[1] || 'Card',
      paid_at: iso(paidAt), local_time: new Date(paidAt).toLocaleString()};
  }],
];
