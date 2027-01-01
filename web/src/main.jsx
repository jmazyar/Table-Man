import React from 'react';
import {createRoot} from 'react-dom/client';
import App from './App';
import {session} from './lib/api';
import {openDeviceScreen} from './lib/screen';
// The main styles, in this order: later parts override earlier ones. They are imported only here: a
// component importing one too would load it before App's other styles and change that order.
import './styles/base.css';
import './styles/landing.css';
import './styles/dashboard.css';
import './styles/guest.css';
import './styles/responsive.css';
import './styles/widgets.css';
import './styles/checkout.css';
import './styles/features.css';
import './styles/layouts.css';
import './styles/touch.css';
import './styles/kiosk.css';

// The online demo starts signed in to its sample restaurant.
if (import.meta.env.VITE_DEMO && !session.token()) session.set('demo');

// Added to a home screen, each area opens as its own app: the server's install file and the name
// follow the page shown, such as the kitchen or the bookings (web.rs, AREAS).
const AREA_NAMES = {floor: 'Tables', kitchen: 'Kitchen', orders: 'Orders', reservations: 'Bookings', waitlist: 'Waitlist'};
function installFor() {
  const params = new URLSearchParams(location.search);
  const area = params.has('owner') && AREA_NAMES[location.hash.slice(1)];
  const kiosk = params.get('kiosk');
  const name = params.has('kitchen') ? 'TableMan kitchen display' : params.has('checkout') ? 'TableMan checkout'
    : kiosk ? (kiosk === 'scan' ? 'TableMan self-checkout' : 'TableMan kiosk')
    : area ? `TableMan ${area.toLowerCase()}` : null;
  if (name || params.has('owner')) document.querySelector('meta[name="apple-mobile-web-app-title"]')?.setAttribute('content', name || 'TableMan');
  if (import.meta.env.VITE_DEMO) return;
  const link = document.querySelector('link[rel="manifest"]');
  if (link) link.href = `/manifest.webmanifest?start=${encodeURIComponent(location.pathname + location.search + location.hash)}`;
}
openDeviceScreen();
installFor();
window.addEventListener('hashchange', installFor);

createRoot(document.getElementById('app')).render(<App/>);
