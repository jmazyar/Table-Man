import {base} from './format';

// The screen this device is kept on, such as the kitchen at the pass: it opens there and shows
// only that screen. It is kept on the device, so one app icon serves every device and each opens
// where it is used. None: the device starts at the list of screens.
const KEY = 'tableman.screen';

/** Every screen a person can work on: [id, label, what it is for]. */
export const SCREENS = [
  ['floor', 'Serving', 'Tables, guests\' requests and bills'],
  ['kitchen', 'Kitchen', 'Tickets from new to served'],
  ['orders', 'Orders', 'Every order: tables, takeaway, delivery and apps'],
  ['reservations', 'Bookings', 'Today\'s and coming bookings'],
  ['waitlist', 'Waitlist', 'Walk-ins waiting for a table'],
  ['kitchen-display', 'Kitchen display', 'Large tickets for a screen at the pass'],
  ['checkout-screen', 'Checkout screen', 'Guests pay at the counter by themselves'],
];

export function deviceScreen() {
  try { return localStorage.getItem(KEY) || ''; } catch { return ''; }
}

export function setDeviceScreen(id) {
  try { if (id) localStorage.setItem(KEY, id); else localStorage.removeItem(KEY); } catch { /* private mode */ }
}

// Only when the app starts at the dashboard without naming a page: moving around inside it, or an
// icon added from one page, still goes where it says.
export function openDeviceScreen() {
  let starting = true;
  try { starting = !sessionStorage.getItem('tableman.started'); sessionStorage.setItem('tableman.started', '1'); } catch { /* private mode */ }
  const params = new URLSearchParams(location.search);
  const screen = deviceScreen();
  if (!starting || !screen || location.hash || [...params.keys()].join() !== 'owner') return;
  if (screen === 'kitchen-display') history.replaceState(null, '', `${base}?kitchen=1`);
  else if (screen === 'checkout-screen') history.replaceState(null, '', `${base}?checkout=1`);
  else history.replaceState(null, '', `${base}?owner=1#${screen}`);
}
