import React, {useEffect, useRef, useState} from 'react';
import QRCode from 'qrcode';
import QRCard, {printCodes, tableCodeImage} from '../components/QRCard';
import {dashboardUrl, isLocalAddress, restaurantUrl} from '../lib/format';
import {useResource} from '../lib/hooks';
import {markSetup} from './Manage';

function ShareLink({label, url, copyLabel, viewLabel, onMessage}) {
  return <div className="card share-link">
    <input aria-label={label} readOnly value={url} onFocus={e => e.target.select()}/>
    <button className="secondary" onClick={() => navigator.clipboard?.writeText(url).then(() => onMessage('Link copied.')).catch(() => onMessage('Select the link to copy it.'))}>{copyLabel}</button>
    <a className="button-link" href={url} target="_blank" rel="noreferrer">{viewLabel}</a>
  </div>;
}

/** A short name for a device from its browser's description, such as "iPad · Safari". */
export function deviceName(agent = '') {
  const kind = /iPad/.test(agent) ? 'iPad' : /iPhone/.test(agent) ? 'iPhone'
    : /Android/.test(agent) ? (/Mobile/.test(agent) ? 'Android phone' : 'Android tablet')
    : /Windows/.test(agent) ? 'Windows computer' : /Macintosh|Mac OS X/.test(agent) ? 'Mac or iPad' : /Linux|CrOS/.test(agent) ? 'Computer' : 'Device';
  const browser = /Edg\//.test(agent) ? 'Edge' : /SamsungBrowser/.test(agent) ? 'Samsung Internet' : /Firefox|FxiOS/.test(agent) ? 'Firefox'
    : /Chrome|CriOS/.test(agent) ? 'Chrome' : /Safari/.test(agent) ? 'Safari' : '';
  return browser ? `${kind} · ${browser}` : kind;
}

function ago(iso) {
  const minutes = Math.round((Date.now() - Date.parse(iso)) / 60000);
  return minutes < 1 ? 'just now' : `${minutes} min ago`;
}

/** Shows which tablets and phones have reached TableMan, so a new device can be checked at once. */
function DeviceCheck({restaurant}) {
  const network = useResource('/network', {poll: 5000});
  const devices = network.data?.devices || [];
  // Once per visit is enough: the step stays marked.
  const marked = useRef(false);
  useEffect(() => { if (devices.length && !marked.current) { marked.current = true; markSetup(restaurant, 'devices').catch(() => {}); } }, [devices.length]);
  if (!network.data) return null;
  return <div className="card device-check">
    <h3>Connected devices</h3>
    {devices.length ? <>
      <p>These devices signed in to TableMan in the last 15 minutes:</p>
      <ul className="device-list">{devices.map(device => <li key={device.address}>
        <strong>{deviceName(device.agent)}</strong>
        <span>{[device.user, device.address, ago(device.seen_at)].filter(Boolean).join(' · ')}{device.this_device ? ' · this device' : ''}</span>
      </li>)}</ul>
    </> : <p role="status">No tablet or phone has signed in yet. Open the address above on one and sign in: it appears here within a few seconds. This list updates by itself.</p>}
    <details>
      <summary>A device cannot connect?</summary>
      <ul>
        <li>Connect it to the same Wi-Fi as this computer, not a guest network or mobile data. Guest networks often stop devices reaching each other.</li>
        <li>Type the address exactly as shown, starting with <code>http://</code> and including the number after the colon.</li>
        <li>Windows: when TableMan first started, Windows asked whether to allow it on networks. If you missed that, open Settings → Privacy &amp; security → Windows Security → Firewall &amp; network protection → Allow an app through firewall, and allow TableMan on private networks.</li>
        <li>Mac: System Settings → Network → Firewall → Options, and allow TableMan.</li>
        <li>Many Android devices do not understand the <code>.local</code> name: use the number address or scan the QR code.</li>
        <li>The address can change when the router restarts. Check it here again, and reprint the table codes if it changed. Your router's settings can reserve a fixed address for this computer.</li>
      </ul>
    </details>
  </div>;
}

/** The address and a QR code that staff scan to open TableMan on their tablet or phone. */
function StaffDevices({reachable, localAddress, loopbackOnly}) {
  const canvas = useRef(null);
  const url = dashboardUrl();
  useEffect(() => { if (reachable) QRCode.toCanvas(canvas.current, url, {width: 180, margin: 2}); }, [url, reachable]);
  return <div className="card staff-devices">
    <div>
      <h3>Open TableMan on tablets and phones</h3>
      {reachable ? <>
        <p>On a device connected to the same Wi-Fi, scan this code with the camera or type the address:</p>
        <p className="device-address">{url.replace(/\?owner=1$/, '')}</p>
        {localAddress && <p>Easier to type: <strong className="device-name">{localAddress}</strong>. This name works on iPhones, iPads, Macs and Windows computers. Many Android devices need the number address above or the QR code.</p>}
        <p>Then sign in and add it to the home screen: in Safari use Share → Add to Home Screen, in Chrome use the menu → Install app.</p>
      </> : loopbackOnly ? <p>TableMan only accepts connections from this computer, because its HOST setting is 127.0.0.1. Set HOST to 0.0.0.0 (or remove it) and restart TableMan.</p>
      : <p>TableMan has no network address that other devices can use. Connect this computer to your Wi-Fi network and restart TableMan.</p>}
    </div>
    {reachable && <canvas ref={canvas} aria-label="QR code for the dashboard address"/>}
  </div>;
}

/** The public link while the TableMan window has "Go online" on, or how to get one. */
function OnlineLink({restaurant, onMessage}) {
  const network = useResource('/network', {poll: 10000});
  const online = network.data?.online_address;
  if (!network.data) return null;
  // Cloudflare's free quick links: random, new on every start, without a guarantee.
  const trial = /\.trycloudflare\.com$/.test(online ? new URL(online).hostname : '');
  if (!online) return <p className="online-note">Guests on your Wi-Fi can already order and pay. To take orders from guests anywhere, press <strong>Go online</strong> in the TableMan window on the computer running TableMan. That gives a free trial link, good for trying it out; the <a href="https://jmazyar.github.io/Table-Man/online.html" target="_blank" rel="noreferrer">guide</a> explains how to get a lasting address.</p>;
  return <>
    <h3>{trial ? 'Trial online link' : 'Online link'}</h3>
    {trial
      ? <p>Works from anywhere while TableMan runs, but it <strong>changes every time TableMan starts</strong> and Cloudflare does not guarantee it stays up. Use it to try things out or share it for the day; don't print it. For a lasting address to print or put on Google, see <a href="https://jmazyar.github.io/Table-Man/online.html#your-own-address" target="_blank" rel="noreferrer">your own address</a>.</p>
      : <p>Works from anywhere while TableMan is online. Share it on your website, social media or Google profile.</p>}
    <ShareLink label="Online link" url={`${online}/r/${restaurant.slug}`} copyLabel="Copy online link" viewLabel="Open" onMessage={onMessage}/>
  </>;
}

/** The code for the door: walk-in guests scan it to join the waitlist. */
function WaitlistCode({restaurant}) {
  const canvas = useRef(null);
  const url = `${restaurantUrl(restaurant.slug)}#wait`;
  useEffect(() => { QRCode.toCanvas(canvas.current, url, {width: 180, margin: 2}); }, [url]);
  return <div className="card staff-devices">
    <div>
      <h3>Waitlist code for the door</h3>
      <p>When every table is taken, guests scan this code to join the waitlist. Their phone shows their place in line and tells them when their table is ready.</p>
      <button className="secondary" onClick={() => printCodes(`${restaurant.name} waitlist`, [{label: `${restaurant.name} · Scan to join the waitlist`, image: canvas.current.toDataURL()}])}>Print the code</button>
    </div>
    <canvas ref={canvas} aria-label="QR code for the waitlist"/>
  </div>;
}

export default function Links({restaurant, network}) {
  const [message, setMessage] = useState('');
  // Opened as localhost without a network address: links would point to this computer only.
  const local = isLocalAddress() && !network?.address;
  async function printAll() {
    markSetup(restaurant, 'qr').catch(() => {});
    const codes = await Promise.all(Array.from({length: restaurant.tables_count}, async (_, i) =>
      ({label: `${restaurant.name} · Table ${i + 1}`, image: await tableCodeImage(restaurant.slug, i + 1)})));
    printCodes(`${restaurant.name} table codes`, codes);
  }
  return <section>
    <p className="eyebrow">YOUR TEAM</p>
    <StaffDevices reachable={!local} localAddress={network?.local_address} loopbackOnly={network?.loopback_only}/>
    {!local && restaurant.role !== 'staff' && <DeviceCheck restaurant={restaurant}/>}
    <p className="eyebrow spaced">GUEST ACCESS</p><h2>Your restaurant link</h2>
    <p>Share your restaurant page so guests can view your menu, request a reservation and order. You can add the booking link to your Google Business Profile where supported.</p>
    {message && <p role="status">{message}</p>}
    <ShareLink label="Reservation link" url={`${restaurantUrl(restaurant.slug)}#book`} copyLabel="Copy booking link" viewLabel="View booking page" onMessage={setMessage}/>
    <ShareLink label="Restaurant link" url={restaurantUrl(restaurant.slug)} copyLabel="Copy link" viewLabel="View menu" onMessage={setMessage}/>
    {restaurant.role !== 'staff' && <OnlineLink restaurant={restaurant} onMessage={setMessage}/>}
    {restaurant.waitlist_enabled && <WaitlistCode restaurant={restaurant}/>}
    <div className="sectionhead table-heading"><h2>Table QR codes</h2><button className="secondary" onClick={printAll}>Print all codes</button></div>
    <p>Each code opens the menu and assigns orders to its table. Print a code and place it on that table.</p>
    {local && <p className="qr-notice" role="status">These codes use {location.host}, which a guest's phone cannot reach. Connect this computer to your network and restart TableMan, or open this dashboard using your public domain, then print the codes.</p>}
    <div className="qrgrid">{Array.from({length: restaurant.tables_count}, (_, i) => <QRCard key={i} slug={restaurant.slug} table={i + 1} name={restaurant.name}/>)}</div>
  </section>;
}
