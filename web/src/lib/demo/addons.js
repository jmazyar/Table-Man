/** Add-ons: what the restaurant turned on, and the services the program on a computer connects (addons.rs). */
import {bad, missing} from './util.js';
import {r} from './state.js';

// Add-ons, as addons.rs lists them: [id, group, name, summary, kind, countries, setup, needs]. The kind
// is an older switch of the restaurant ('column:…'), an add-on switch ('on' or 'off' by default), or a
// payment service ('service'), never connected in the demo.
const EUROPE = 'AT BE BG CH CY CZ DE DK EE ES FI FR GB GR HR HU IE IS IT LI LT LU LV MT NL NO PL PT RO SE SI SK';
const ADDONS = [
  ['ordering', 'guests', "Ordering from guests' phones", 'Guests scan the QR code on their table, order, and ask for water, help or the bill. Orders go straight to the kitchen.', 'column:ordering_enabled', '', '#tables'],
  ['bookings', 'guests', 'Online bookings', 'Guests book a table on your guest page and get a confirmation. Staff can always enter phone bookings.', 'column:reservations_enabled', '', '#settings'],
  ['delivery', 'guests', 'Your own delivery', 'Guests order for delivery on your guest page, with their address and phone number. Your own staff deliver.', 'column:delivery_enabled', '', null],
  ['waitlist', 'guests', 'Waitlist', 'When every table is taken, guests join the queue from a QR code at the door and see on their phone when their table is ready.', 'column:waitlist_enabled', '', '#waitlist'],
  ['kiosk', 'guests', 'Self-order kiosk', 'A touch screen in the restaurant where guests order and pay by themselves and get a number, and a self-checkout where they scan the barcodes of products.', 'off', '', '#kiosk'],
  ['checkout', 'paying', 'Checkout screen', 'A tablet at the counter or the table: guests see their bill, split it and pay by card, phone or bank code, and get a receipt.', 'on', '', '#checkout'],
  ['tips', 'paying', 'Tips', 'Guests can add 5, 10 or 15 % on the checkout screen.', 'column:tips_enabled', '', null, 'checkout'],
  ['stripe', 'paying', 'Stripe', 'Online payment and card readers: cards, Apple Pay, Google Pay and local methods, with your own Stripe account.', 'service', 'AU AT BE BR BG CA HR CY CZ DK EE FI FR DE GI GR HK HU IE IT JP LV LI LT LU MY MT MX NL NZ NO PL PT RO SG SK SI ES SE CH TH AE GB US', '#payments'],
  ['mollie', 'paying', 'Mollie', 'Online payment in Europe: cards, iDEAL, Bancontact, Klarna and more, with your own Mollie account.', 'service', EUROPE, '#payments'],
  ['paypal', 'paying', 'PayPal', 'Online payment with PayPal accounts and cards, with your own PayPal business account.', 'service', '', '#payments'],
  ['razorpay', 'paying', 'Razorpay', 'Online payment in India: UPI (Google Pay, PhonePe, Paytm), cards, net banking and wallets.', 'service', 'IN', '#payments'],
  ['mercadopago', 'paying', 'Mercado Pago', 'Online payment in Latin America: cards, Pix, Mercado Pago accounts and local methods.', 'service', 'AR BR CL CO MX PE UY', '#payments'],
  ['paystack', 'paying', 'Paystack', 'Online payment in Africa: cards, bank transfers, USSD and mobile money.', 'service', 'NG GH ZA KE CI', '#payments'],
  ['sumup', 'paying', 'SumUp card readers', "SumUp's card readers take the payment the checkout screen or staff send them.", 'service', 'AT BE BG BR CH CL CO CY CZ DE DK EE ES FI FR GB GR HR HU IE IT LT LU LV MT NL NO PE PL PT RO SE SI SK US', '#payments'],
  ['mergeport', 'delivery_apps', 'Wolt, Uber Eats, Lieferando and more (Mergeport)', 'Orders from Wolt, Uber Eats, Lieferando and Just Eat, foodora, Deliveroo and other apps, through one Mergeport connection.', 'service', 'AT BE CH CZ DE DK EE ES FI FR GB HU IE IT LT LU LV NL NO PL PT SE SK', null],
  ['hubrise', 'delivery_apps', 'Uber Eats, Deliveroo, Just Eat, Glovo, Wolt and more (HubRise)', 'Orders from Uber Eats, Deliveroo, Just Eat and Lieferando, Glovo, Wolt and many ordering websites, through one HubRise connection.', 'service', 'AE AL AM AR AT AU AZ BE BG CA CH CI CL CR CY CZ DE DK DO EC EE ES FI FR GB GE GR GT HR HU IE IL IS IT JP KE KG KW KZ LK LT LU LV MA MD ME MK MT MX NG NL NO NZ PA PL PT RO RS SE SI SK SV TN TR TW UA UG US ZA', null],
  ['ifood', 'delivery_apps', 'iFood', 'Orders from iFood, fetched every 30 seconds, which also keeps your store open on iFood.', 'service', 'BR', null],
  ['doordash_drive', 'couriers', 'DoorDash Drive', 'A DoorDash courier for your own delivery orders.', 'service', 'US CA AU NZ', null, 'delivery'],
  ['stuart', 'couriers', 'Stuart', 'A Stuart courier for your own delivery orders.', 'service', 'FR GB ES PL PT', null, 'delivery'],
  ['thefork', 'booking_sites', 'TheFork', 'Bookings from TheFork and TripAdvisor (formerly also Bookatable).', 'service', 'AT AU BE CH DE DK ES FR GB IT LU MC NL PT SE', null],
  ['opentable', 'booking_sites', 'OpenTable', 'Bookings from OpenTable.', 'service', 'AE AU CA DE GB HK IE JP MX NL NZ SG US', null],
  ['collins', 'booking_sites', 'Collins (DesignMyNight)', 'Bookings from Collins and DesignMyNight.', 'service', 'GB IE', null],
  ['google', 'extras', 'Google', 'Your menu, bookings and ordering from Google Search and Maps, and a button asking guests for a review.', 'on', '', '#google'],
  ['languages', 'extras', 'Menu in more languages', 'Guests choose their language on the guest page; you add the translations of your dishes.', 'on', '', '#menu'],
];
const ADDON_GROUPS = [
  {id: 'guests', title: 'For your guests', about: 'What guests can do by themselves: from their phone at the table, at the door and at home, or at a kiosk in the restaurant.'},
  {id: 'paying', title: 'Taking payment', about: 'Cash and your own card terminal always work. These add a checkout screen and payment services; each service charges its own fees.'},
  {id: 'delivery_apps', title: 'Delivery apps', about: 'Orders from delivery apps go straight to the kitchen, marked as paid in the app. The program on your computer connects them with the keys each service gives you; the demo cannot.'},
  {id: 'couriers', title: 'Couriers', about: 'A courier for your own delivery orders, sent with one tap from the order. The program on your computer connects them with the keys each service gives you; the demo cannot.'},
  {id: 'booking_sites', title: 'Booking sites', about: 'Bookings made on these sites come into the Bookings tab. The program on your computer connects them with the keys each site gives you; the demo cannot.'},
  {id: 'extras', title: 'More', about: 'Being found online, and a menu in more languages.'},
];
const addonOn = ([id, , , , kind]) => kind.startsWith('column:') ? Boolean(r()[kind.slice(7)] ?? ['ordering_enabled', 'reservations_enabled'].includes(kind.slice(7)))
  : kind === 'service' ? false : (r().addons?.[id] ?? kind === 'on');
export const addonsOn = () => ADDONS.filter(addonOn).map(([id]) => id);
function addonsView() {
  const country = r().country_code || null;
  return {country, groups: ADDON_GROUPS, addons: ADDONS.map(a => {
    const [id, group, name, summary, kind, countries, setup, needs = null] = a;
    return {id, group, name, summary, on: addonOn(a), switch: kind !== 'service', here: !countries || countries.split(' ').includes(country), setup, needs};
  })};
}

export const addonRoutes = [
  ['GET', /^\/addons$/, () => addonsView()],
  ['PUT', /^\/addons\/([a-z]+)$/, (m, body) => {
    const addon = ADDONS.find(([id]) => id === m[1]);
    if (!addon) throw missing('No such add-on');
    const [id, , , , kind, , , needs] = addon;
    if (kind === 'service') throw bad('Connect or disconnect this service under More → Payments.');
    const on = Boolean(body.on);
    if (on && needs && !addonsOn().includes(needs)) throw bad(`Turn on ${ADDONS.find(([other]) => other === needs)[2]} first.`);
    if (kind.startsWith('column:')) r()[kind.slice(7)] = on;
    else (r().addons ||= {})[id] = on;
    if (!on) for (const other of ADDONS) if (other[7] === id && other[4].startsWith('column:')) r()[other[4].slice(7)] = false;
    return addonsView();
  }],
];
