import {base} from './format';

// The screen this device opens on, such as the kitchen display at the pass. It is kept on the
// device, so one app icon serves every device and each opens where it is used.
const KEY = 'tableman.screen';

export const SCREENS = [
  ['', 'Tables'], ['kitchen', 'Kitchen'], ['orders', 'Orders'], ['reservations', 'Bookings'], ['waitlist', 'Waitlist'],
  ['kitchen-display', 'Kitchen display'], ['checkout-screen', 'Checkout screen'],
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
