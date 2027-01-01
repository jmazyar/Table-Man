import React, {useEffect, useState} from 'react';
import {api} from '../lib/api';
import {isLocalAddress, money, requestLabel, setShareOrigin, time} from '../lib/format';
import {useConnection} from '../lib/connection';
import {useResource} from '../lib/hooks';
import {alertsEnabled, setAlertsEnabled} from '../lib/alerts';
import {LiveProvider, useLive} from './live';
import Floor from './Floor';
import Kitchen from './Kitchen';
import Service from './Service';
import Reservations from './Reservations';
import Orders from './Orders';
import Menu from './Menu';
import Links from './Links';
import Reports from './Reports';
import GuestDesign from './GuestDesign';
import Settings from './Settings';
import Staff from './Staff';
import Account from './Account';
import Backup from './Backup';
import Payments from './Payments';
import GoogleSetup from './GoogleSetup';
import CheckoutSettings from './CheckoutSettings';
import KioskSettings from './KioskSettings';
import DayClose from './DayClose';
import WaitlistBoard from './WaitlistBoard';
import Manage, {SetupChecklist} from './Manage';
import RefundAlerts from './RefundAlerts';
import QuickStart from './QuickStart';
import Addons from './Addons';
import {SCREENS, deviceScreen, screenHref, setDeviceScreen} from '../lib/screen';
import {staffVars, useStaffBrand} from '../lib/brand';
import {setPrintBrand} from '../components/QRCard';
import ConnectionBar from '../components/ConnectionBar';
import '../styles/home.css';

const rank = {owner: 0, manager: 1, staff: 2};
/** The screens used during service: always one tap away. [id, label, minimum role] */
const SERVICE = [['floor', 'Tables', 'staff'], ['kitchen', 'Kitchen', 'staff'], ['orders', 'Orders', 'staff'], ['reservations', 'Bookings', 'staff'], ['waitlist', 'Waitlist', 'staff']];
/** Everything else, as tiles under "More", in groups. [id, label, minimum role, description, group] */
const MANAGE = [
  ['addons', 'Add-ons', 'manager', 'Turn on what you use: ordering from phones, bookings, waitlist, checkout screen, payment services and more.'],
  ['service', 'Table requests', 'staff', 'Water, help and bill requests from guests at their tables.'],
  ['menu', 'Menu', 'staff', 'Dishes, prices and photos. Mark dishes sold out.'],
  ['tables', 'Links & QR', 'manager', 'Table QR codes, your guest link and connecting tablets.'],
  ['reports', 'Reports', 'manager', 'Sales, best sellers, bookings and spreadsheet export.'],
  ['day', 'End of day', 'manager', 'Today\'s takings by cash, card and app payments, the cash count and a day report to print.'],
  ['design', 'Brand kit', 'manager', 'Logo, colours and look of your guest pages, receipts, checkout screen and printed codes.'],
  ['google', 'Google', 'manager', 'Show your menu, bookings and ordering on Google, and collect reviews.'],
  ['settings', 'Settings', 'manager', 'Restaurant details, payment at the table, tax, opening hours and email.'],
  ['checkout', 'Checkout screen', 'manager', 'A touch screen where guests pay by card, WeChat Pay, Alipay, PayNow and more, with a receipt.'],
  ['kiosk', 'Self-order kiosk', 'manager', 'A touch screen where guests order and pay by themselves, and a self-checkout that scans barcodes.'],
  ['payments', 'Payments', 'owner', 'Online payment and card readers, with your own Stripe, Mollie, PayPal or SumUp account.'],
  ['staff', 'Team', 'owner', 'Sign-ins for managers and staff.'],
  ['backup', 'Backup', 'owner', 'Save everything to one file, or restore it on a new computer.'],
  ['account', 'Account', 'staff', 'Your password.'],
];
export const can = (me, role) => rank[me.role] <= rank[role];
/** Pages that belong to an add-on: page id -> add-on id. */
const ADDON_PAGES = {checkout: 'checkout', kiosk: 'kiosk', google: 'google'};
/** The groups of tiles under "More", in order: [title, page ids]. */
export const MANAGE_GROUPS = [
  ['Every day', ['menu', 'service', 'day', 'reports']],
  ['Your restaurant', ['settings', 'design', 'tables', 'addons']],
  ['Guests paying and finding you', ['payments', 'checkout', 'kiosk', 'google']],
  ['Team and safety', ['staff', 'backup', 'account']],
];

export default function Dashboard({logout, onTokenChange}) {
  const [me, setMe] = useState(null);
  const [error, setError] = useState('');
  const [network, setNetwork] = useState(null);
  const load = async () => {
    try {
      const [profile, net] = await Promise.all([api('/me'), api('/network').catch(() => ({address: null}))]);
      if (isLocalAddress() && net.address) setShareOrigin(new URL(net.address).origin);
      setNetwork(net);
      setMe(profile);
      setError('');
    } catch (e) { setError(e.message); }
  };
  useEffect(() => { load(); }, []);
  if (!me) return <p role="status" className="loading">{error || 'Loading dashboard…'}</p>;
  return <LiveProvider><DashboardBody me={me} network={network} reloadMe={load} logout={logout} onTokenChange={onTokenChange}/></LiveProvider>;
}

function DashboardBody({me, network, reloadMe, logout, onTokenChange}) {
  // The waitlist tab shows while the restaurant uses one (Settings).
  const service = SERVICE.filter(([id, , role]) => can(me, role) && (id !== 'waitlist' || me.waitlist_enabled));
  // Pages of add-ons that are off are hidden.
  const manage = MANAGE.filter(([id, , role]) => can(me, role) && (!ADDON_PAGES[id] || me.addons?.includes(ADDON_PAGES[id])));
  const ids = [...service, ...manage].map(([id]) => id).concat('home', 'manage', can(me, 'manager') ? ['start'] : []);
  const fromHash = () => ids.includes(location.hash.slice(1)) ? location.hash.slice(1) : 'home';
  const [active, setActive] = useState(fromHash);
  const [alerts, setAlerts] = useState(alertsEnabled);
  const [screen, setScreen] = useState(deviceScreen);
  useStaffBrand(me);
  useEffect(() => { setPrintBrand({logo: me.logo_url, color: staffVars(me)['--accent']}); }, [me.logo_url, me.brand_color, me.hero_style]);
  const live = useLive();
  useEffect(() => {
    const update = () => setActive(fromHash());
    window.addEventListener('hashchange', update);
    update();
    return () => window.removeEventListener('hashchange', update);
  }, [me.role, me.waitlist_enabled, me.addons?.join()]);
  const badges = {
    floor: live.requests.length,
    kitchen: live.orders.filter(o => o.status === 'new').length,
  };
  const inManage = active === 'manage' || manage.some(([id]) => id === active);
  async function toggleAlerts() { await setAlertsEnabled(!alerts); setAlerts(!alerts); }
  const keep = id => { setDeviceScreen(id); setScreen(id); };
  // A device kept on one screen shows only that screen: no tabs, nothing else to choose.
  const focused = screen && screen === active;
  const screens = SCREENS.filter(([id]) => ids.includes(id)
    || id === 'kitchen-display' || (id === 'checkout-screen' && me.addons?.includes('checkout'))
    || (['kiosk-screen', 'self-checkout'].includes(id) && me.addons?.includes('kiosk')));

  const views = {
    home: <Home me={me} screens={screens} badges={badges} kept={screen} keep={keep}/>,
    floor: <Floor restaurant={me}/>,
    manage: <Manage me={me} pages={manage} groups={MANAGE_GROUPS}/>,
    start: <QuickStart me={me} reload={reloadMe}/>,
    kitchen: <Kitchen/>,
    service: <Service/>,
    reservations: <Reservations restaurant={me}/>,
    waitlist: <WaitlistBoard restaurant={me}/>,
    orders: <Orders restaurant={me}/>,
    menu: <Menu restaurant={me} canEdit={can(me, 'manager')}/>,
    tables: <Links restaurant={me} network={network}/>,
    reports: <Reports restaurant={me}/>,
    day: <DayClose restaurant={me}/>,
    design: <GuestDesign me={me} reload={reloadMe}/>,
    settings: <Settings me={me} reload={reloadMe}/>,
    staff: <Staff/>,
    backup: <Backup me={me} reload={reloadMe}/>,
    payments: <Payments/>,
    google: <GoogleSetup me={me}/>,
    addons: <Addons me={me} reload={reloadMe}/>,
    checkout: <CheckoutSettings me={me}/>,
    kiosk: <KioskSettings me={me}/>,
    account: <Account me={me} logout={logout} onTokenChange={onTokenChange}/>,
  };

  const current = SCREENS.find(([id]) => id === active);
  return <>
    <ConnectionBar/>
    <div className="top dashboard-top">
      <div>
        <h1 className="dashboard-name">{me.logo_url && <img className="brand-logo small" src={me.logo_url} alt=""/>}{me.name}
          {current && <span className="screen-chip">{current[1]}</span>}</h1>
        <p className="signed-in">Signed in as {me.user_name} · {me.role}</p>
      </div>
      <div className="top-actions">
        <button type="button" className={alerts ? '' : 'secondary'} aria-pressed={alerts} onClick={toggleAlerts}>{alerts ? 'Sound on' : 'Sound off'}</button>
        {active !== 'home' && <a className="button-link secondary-link" href="#home">Screens</a>}
      </div>
    </div>
    {!focused && active !== 'home' && <nav className="dashboard-nav" aria-label="Restaurant management">
      {service.map(([id, label]) => <a key={id} href={`#${id}`} aria-current={active === id ? 'page' : undefined}>
        {id === 'floor' ? 'Tables' : label}{badges[id] > 0 && <span className="badge" aria-label={`${badges[id]} new`}>{badges[id]}</span>}
      </a>)}
      <a href="#manage" aria-current={inManage ? 'page' : undefined}>More</a>
    </nav>}
    {live.error && <p role="alert">{live.error}</p>}
    <RefundAlerts canResolve={can(me, 'manager')}/>
    {active !== 'manage' && inManage && <a className="back-link" href="#manage">← More</a>}
    {views[active]}
  </>;
}

/** Tiles that come first or last on the start page for each kind of place (Settings): a café and a
 * takeaway shop work from their orders, and a takeaway shop has no use for a table plan up front.
 * Other kinds, and restaurants that have not said, keep the usual order. */
const TILE_ORDER = {
  cafe: {first: ['orders'], last: []},
  takeaway: {first: ['orders', 'kitchen'], last: ['floor']},
};

function orderScreens(screens, kind) {
  const order = TILE_ORDER[kind];
  if (!order) return screens;
  const place = id => order.first.includes(id) ? order.first.indexOf(id) - 100 : order.last.includes(id) ? 100 : 0;
  // Sorting keeps the usual order among tiles with the same place.
  return [...screens].sort((a, b) => place(a[0]) - place(b[0]));
}

/** At most this many tables are listed; the rest are counted, so the start page stays short. */
const TABLE_LINES = 6;

/** What needs doing now, so staff need not open every screen to find out: new and ready orders,
 * tables waiting for something, today's next bookings, and whether this device reaches TableMan.
 * Orders and requests come from what the dashboard polls anyway (live.jsx); open bills and
 * bookings are fetched here. Each line leads to the screen where it is dealt with. */
function Today({me}) {
  const live = useLive();
  const {online} = useConnection();
  const tables = useResource('/tables', {poll: 20000});
  const bookings = useResource('/reservations?scope=upcoming', {poll: 20000, enabled: Boolean(me.reservations_enabled)});
  const fresh = live.orders.filter(o => o.status === 'new').length;
  const ready = live.orders.filter(o => o.status === 'ready').length;
  // One line per table with everything it waits for: guests' requests, then an open bill.
  const waiting = new Map();
  const add = (number, what) => {
    const list = waiting.get(number) || [];
    if (!list.includes(what)) waiting.set(number, [...list, what]);
  };
  live.requests.filter(r => r.table_number != null).forEach(r => add(r.table_number, (requestLabel[r.request_type] || 'Request').toLowerCase()));
  (tables.data || []).filter(t => t.unpaid_total > 0).forEach(t => add(t.table_number, `open bill ${money(t.unpaid_total, me.currency)}`));
  const attention = [...waiting].sort(([a], [b]) => a - b);
  // Today's bookings still to come; one that started a little while ago may still be on its way.
  const today = new Date().toDateString();
  const since = Date.now() - 30 * 60000;
  const next = me.reservations_enabled ? (bookings.data || []).filter(b => ['pending', 'confirmed'].includes(b.status)
    && new Date(b.starts_at).toDateString() === today && Date.parse(b.starts_at) >= since).slice(0, 4) : [];
  const calm = !fresh && !ready && !attention.length;
  return <section className="card today" aria-labelledby="today-title">
    <div className="today-head">
      <h2 id="today-title">Today</h2>
      <span className={`today-connection${online ? '' : ' offline'}`}>{online ? 'Connected to TableMan' : 'Cannot reach TableMan'}</span>
    </div>
    {!live.loaded ? <p className="today-calm">{online && !live.error ? 'Looking at what is waiting…' : 'Waiting for TableMan to answer…'}</p>
      : calm ? <p className="today-calm">Nothing waiting right now.</p>
      : <ul className="today-list">
        {fresh > 0 && <li><a href="#kitchen"><strong>{fresh}</strong> new {fresh === 1 ? 'order' : 'orders'} waiting</a></li>}
        {ready > 0 && <li><a href="#orders"><strong>{ready}</strong> {ready === 1 ? 'order' : 'orders'} {me.shop_kind === 'takeaway' ? 'ready to hand over' : 'ready to serve'}</a></li>}
        {attention.slice(0, TABLE_LINES).map(([number, what]) => <li key={number}><a href="#floor">Table {number} · {what.join(' · ')}</a></li>)}
        {attention.length > TABLE_LINES && <li><a href="#floor">{attention.length - TABLE_LINES} more {attention.length - TABLE_LINES === 1 ? 'table' : 'tables'}</a></li>}
      </ul>}
    {next.length > 0 && <>
      <h3>Next bookings today</h3>
      <ul className="today-list">
        {next.map(b => <li key={b.id}><a href="#reservations">{time(b.starts_at)} · {b.guest_name} · {b.party_size} {b.party_size === 1 ? 'guest' : 'guests'}{b.status === 'pending' ? ' · to confirm' : ''}</a></li>)}
      </ul>
    </>}
  </section>;
}

/** The start: what is waiting today, then what is this person doing now? One large tile per
 * screen, with what waits there, and the choice to keep this device on one screen. */
function Home({me, screens, badges, kept, keep}) {
  const [keeping, setKeeping] = useState(Boolean(kept));
  const label = SCREENS.find(([id]) => id === kept)?.[1];
  return <section className="home">
    {can(me, 'manager') && <SetupChecklist me={me} compact/>}
    <Today me={me}/>
    <h2>What are you working on?</h2>
    <div className="screen-grid">
      {orderScreens(screens, me.shop_kind).map(([id, name, hint]) => <a key={id} className="screen-tile" href={screenHref(id)} onClick={() => { if (keeping) keep(id); }}>
        <strong>{name}{badges[id] > 0 && <span className="badge" aria-label={`${badges[id]} new`}>{badges[id]}</span>}</strong>
        <span>{hint}</span>
      </a>)}
      <a className="screen-tile more" href="#manage"><strong>More</strong><span>Menu, settings, reports, team and backups</span></a>
    </div>
    <div className="card keep-screen">
      {kept ? <>
        <p>This device is kept on <strong>{label || kept}</strong>: it opens there and shows only that screen. <strong>Screens</strong> at the top leads back here.</p>
        <button type="button" className="secondary" onClick={() => { keep(''); setKeeping(false); }}>Stop keeping it there</button>
      </> : <label className="delivery-toggle"><input type="checkbox" checked={keeping} onChange={e => setKeeping(e.target.checked)}/>
        Keep this device on the screen I choose next: for a tablet in the kitchen, at the bar or at the counter. It then opens there and shows only that screen.</label>}
    </div>
  </section>;
}
