/**
 * The online demo's stand-in for the TableMan server. It answers the same /api requests with the
 * same JSON, from sample data kept in this browser's localStorage, so the demo needs no server.
 * Only the demo build loads these files (VITE_DEMO=1). Uploaded photos last until the page reloads.
 *
 * Each area keeps its own routes; they all read and change the one database in state.js.
 */
import {Fail, missing} from './util.js';
import {ready, save} from './state.js';
import {restaurantRoutes} from './restaurant.js';
import {addonRoutes} from './addons.js';
import {menuRoutes} from './menu.js';
import {orderRoutes} from './orders.js';
import {tableRoutes} from './tables.js';
import {reservationRoutes} from './reservations.js';
import {waitlistRoutes} from './waitlist.js';
import {reportRoutes} from './reports.js';
import {checkoutRoutes} from './checkout.js';
import {kioskRoutes} from './kiosk.js';

export {resetDemo} from './state.js';

/** [method, path pattern, handler(match, body, query)]: every pattern is anchored, so their order does not matter. */
const routes = [...restaurantRoutes, ...addonRoutes, ...menuRoutes, ...orderRoutes, ...tableRoutes, ...reservationRoutes,
  ...waitlistRoutes, ...reportRoutes, ...checkoutRoutes, ...kioskRoutes];

/** Answers a request for /api/... as the server would. Same signature as fetch(). */
export async function demoFetch(url, init = {}) {
  ready();
  const address = new URL(url, location.origin);
  const path = address.pathname.replace(/^\/api/, '');
  const method = (init.method || 'GET').toUpperCase();
  const route = routes.find(([m, pattern]) => m === method && pattern.test(path));
  try {
    if (!route) throw missing('Not found');
    let body = init.body ?? null;
    if (typeof body === 'string') body = JSON.parse(body);
    const result = await route[2](path.match(route[1]), body ?? {}, address.searchParams);
    if (method !== 'GET') save();
    if (result instanceof Response) return result;
    return new Response(JSON.stringify(result), {headers: {'Content-Type': 'application/json'}});
  } catch (error) {
    const status = error instanceof Fail ? error.status : error instanceof SyntaxError ? 400 : 500;
    if (status === 500) console.error(error);
    return new Response(JSON.stringify({detail: status === 500 ? 'Something went wrong' : error.message}), {status, headers: {'Content-Type': 'application/json'}});
  }
}
