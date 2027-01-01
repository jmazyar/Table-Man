/** The demo restaurant's sample data: a menu, two weeks of orders, tonight's service and some bookings. */
import {DAY, iso, localZone, MINUTE, token} from './util.js';

const SLUG = 'demo-bistro';

/** Barcodes of the bottled drinks, to try the self-checkout. */
const BARCODES = {'House lemonade': '4006381333931', 'Glass of red wine': '8001234567890', Espresso: '4012345678901'};

export function seed() {
  const now = Date.now();
  const menu = [
    ['Tomato soup', 'Roasted tomatoes, basil, sourdough croutons', 650, 'Starters', 'wheat'],
    ['Burrata', 'Burrata, peach, rocket, olive oil', 1150, 'Starters', 'milk'],
    ['Crispy calamari', 'Lemon aioli', 990, 'Starters', 'egg, molluscs, wheat'],
    ['Wild mushroom risotto', 'Parmesan, thyme, truffle oil', 1650, 'Mains', 'milk'],
    ['Grilled sea bass', 'Fennel, capers, new potatoes', 2250, 'Mains', 'fish'],
    ['Bistro burger', 'Aged beef, cheddar, pickles, fries', 1790, 'Mains', 'milk, wheat, mustard'],
    ['Garden bowl', 'Quinoa, roasted vegetables, tahini', 1450, 'Mains', 'sesame'],
    ['Chocolate tart', 'Sea salt, crème fraîche', 790, 'Desserts', 'milk, egg, wheat'],
    ['Lemon sorbet', '', 550, 'Desserts', ''],
    ['House lemonade', 'Mint and lime', 450, 'Drinks', ''],
    ['Espresso', '', 280, 'Drinks', ''],
    ['Glass of red wine', 'Primitivo, Puglia', 690, 'Drinks', 'sulphites'],
  ].map(([name, description, price, category, allergens], i) =>
    ({id: i + 1, name, description, price, category, allergens, available: name !== 'Lemon sorbet', position: i + 1, barcode: BARCODES[name] || null}));
  const byName = Object.fromEntries(menu.map(item => [item.name, item]));
  const lines = names => names.map(name => ({id: byName[name].id, name, price: byName[name].price}));

  const orders = [];
  let id = 1;
  const order = (minutesAgo, fields, names) => {
    const items = lines(names);
    const at = now - minutesAgo * MINUTE;
    orders.push({
      id: id++, table_number: null, items, total: items.reduce((sum, item) => sum + item.price, 0), currency: 'EUR',
      status: 'new', fulfillment: 'table', payment_method: null, payment_status: 'unpaid', paid_at: null,
      delivery_name: null, delivery_phone: null, delivery_address: null, note: null, source: 'guest',
      created_at: iso(at), updated_at: iso(at), public_token: token(), ...fields,
    });
  };
  // Two weeks of completed orders for the reports.
  const sets = [['Tomato soup', 'Bistro burger', 'House lemonade'], ['Burrata', 'Grilled sea bass', 'Glass of red wine'],
    ['Wild mushroom risotto', 'Espresso'], ['Garden bowl', 'House lemonade', 'Chocolate tart'], ['Crispy calamari', 'Bistro burger', 'Bistro burger']];
  for (let day = 14; day >= 1; day--) {
    for (let n = 0; n < 3 + (day % 4); n++) {
      const takeaway = n % 3 === 2;
      order(day * 1440 - 600 + n * 50, {
        status: 'completed', payment_status: 'paid', payment_method: n % 2 ? 'cash' : 'card', paid_at: iso(now - day * DAY + n * 50 * MINUTE),
        table_number: takeaway ? null : 1 + ((day + n) % 8), fulfillment: takeaway ? 'takeaway' : 'table', source: n % 4 === 0 ? 'staff' : 'guest',
      }, sets[(day + n) % sets.length]);
    }
  }
  // Tonight's service.
  order(38, {table_number: 2, status: 'ready'}, ['Burrata', 'Grilled sea bass', 'Glass of red wine']);
  order(24, {table_number: 5, status: 'preparing', note: 'No onions, please'}, ['Bistro burger', 'Bistro burger', 'House lemonade']);
  order(12, {table_number: 3, status: 'accepted', source: 'staff'}, ['Wild mushroom risotto', 'Garden bowl']);
  order(4, {table_number: 5, status: 'new'}, ['Chocolate tart', 'Espresso', 'Espresso']);
  order(2, {fulfillment: 'takeaway', status: 'new', payment_method: 'card'}, ['Tomato soup', 'Garden bowl']);

  const today = new Date(); today.setHours(0, 0, 0, 0);
  const at = (days, hour, minute = 0) => { const d = new Date(today); d.setDate(d.getDate() + days); d.setHours(hour, minute); return d.getTime(); };
  const soon = new Date(now + 90 * MINUTE); soon.setMinutes(soon.getMinutes() < 30 ? 30 : 60, 0, 0);
  let rid = 1;
  const booking = (start, guest_name, party_size, status, fields = {}) => ({
    id: rid++, guest_name, contact: fields.contact || 'guest@example.com', party_size, starts_at: iso(start), status,
    note: fields.note || null, table_number: fields.table_number || null, public_token: token(), created_at: iso(now - 2 * DAY),
  });
  const reservations = [
    booking(soon.getTime(), 'Maria Rossi', 4, 'confirmed', {table_number: 6, note: 'Birthday'}),
    booking(at(1, 19), 'James Carter', 2, 'pending', {contact: '+44 7700 900123'}),
    booking(at(1, 20), 'Lena Fischer', 6, 'confirmed', {table_number: 8}),
    booking(at(2, 12, 30), 'Aiko Tanaka', 3, 'pending', {note: 'High chair'}),
    booking(at(-1, 19), 'Tom Becker', 2, 'seated'),
    booking(at(-2, 20), 'Sara Novak', 4, 'no_show'),
  ];

  const hours = [];
  for (let weekday = 1; weekday <= 7; weekday++) {
    if (weekday !== 1) hours.push({weekday, opens: '12:00', closes: '15:00'});
    hours.push({weekday, opens: '18:00', closes: '23:00'});
  }
  return {
    version: 1,
    restaurant: {
      id: 1, name: 'Demo Bistro', email: 'owner@demo-bistro.example', slug: SLUG, tables_count: 8, currency: 'EUR',
      delivery_enabled: true, google_review_url: null, country_code: 'DE', accept_cash: true, accept_card: true,
      hero_color: '#355e43', hero_message: 'Make yourself at home. Good food is just a few taps away.', hero_style: 'garden',
      timezone: localZone(), duration: 90, capacity: null, auto_confirm: false, ordering_enabled: true, reservations_enabled: true,
      shop_kind: 'restaurant',
    },
    hours, menu, orders, reservations,
    tables: {2: 'occupied', 3: 'occupied', 5: 'occupied', 7: 'cleaning'},
    requests: [{id: 1, owner_id: 1, table_number: 2, request_type: 'bill', status: 'new', created_at: iso(now - 3 * MINUTE), completed_at: null}],
    staff: [
      {id: 1, name: 'Alex Morgan', email: 'alex@demo-bistro.example', role: 'manager', created_at: iso(now - 30 * DAY)},
      {id: 2, name: 'Sam Lee', email: 'sam@demo-bistro.example', role: 'staff', created_at: iso(now - 10 * DAY)},
    ],
    next: 1000,
  };
}
