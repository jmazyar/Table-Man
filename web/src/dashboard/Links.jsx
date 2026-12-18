import React, {useEffect, useRef, useState} from 'react';
import QRCode from 'qrcode';
import QRCard, {printCodes, tableCodeImage} from '../components/QRCard';
import {dashboardUrl, isLocalAddress, restaurantUrl} from '../lib/format';
import {markSetup} from './Manage';

function ShareLink({label, url, copyLabel, viewLabel, onMessage}) {
  return <div className="card share-link">
    <input aria-label={label} readOnly value={url} onFocus={e => e.target.select()}/>
    <button className="secondary" onClick={() => navigator.clipboard?.writeText(url).then(() => onMessage('Link copied.')).catch(() => onMessage('Select the link to copy it.'))}>{copyLabel}</button>
    <a className="button-link" href={url} target="_blank" rel="noreferrer">{viewLabel}</a>
  </div>;
}

/** The address and a QR code that staff scan to open TableMan on their tablet or phone. */
function StaffDevices({reachable, localAddress}) {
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
      </> : <p>TableMan has no network address that other devices can use. Connect this computer to your Wi-Fi network and restart TableMan. When TableMan runs in Docker, set PUBLIC_URL to this computer's address, such as http://192.168.1.20:8080.</p>}
    </div>
    {reachable && <canvas ref={canvas} aria-label="QR code for the dashboard address"/>}
  </div>;
}

export default function Links({restaurant, network}) {
  const [message, setMessage] = useState('');
  // Opened as localhost without a network address: links would point to this computer only.
  const local = isLocalAddress() && !network?.address;
  async function printAll() {
    markSetup(restaurant, 'qr');
    const codes = await Promise.all(Array.from({length: restaurant.tables_count}, async (_, i) =>
      ({label: `${restaurant.name} · Table ${i + 1}`, image: await tableCodeImage(restaurant.slug, i + 1)})));
    printCodes(`${restaurant.name} table codes`, codes);
  }
  return <section>
    <p className="eyebrow">YOUR TEAM</p>
    <StaffDevices reachable={!local} localAddress={network?.local_address}/>
    <p className="eyebrow spaced">GUEST ACCESS</p><h2>Your restaurant link</h2>
    <p>Share your restaurant page so guests can view your menu, request a reservation and order. You can add the booking link to your Google Business Profile where supported.</p>
    {message && <p role="status">{message}</p>}
    <ShareLink label="Reservation link" url={`${restaurantUrl(restaurant.slug)}#book`} copyLabel="Copy booking link" viewLabel="View booking page" onMessage={setMessage}/>
    <ShareLink label="Restaurant link" url={restaurantUrl(restaurant.slug)} copyLabel="Copy link" viewLabel="View menu" onMessage={setMessage}/>
    <div className="sectionhead table-heading"><h2>Table QR codes</h2><button className="secondary" onClick={printAll}>Print all codes</button></div>
    <p>Each code opens the menu and assigns orders to its table. Print a code and place it on that table.</p>
    {local && <p className="qr-notice" role="status">These codes use {location.host}, which a guest's phone cannot reach. Connect this computer to your network and restart TableMan, or open this dashboard using your public domain, then print the codes.</p>}
    <div className="qrgrid">{Array.from({length: restaurant.tables_count}, (_, i) => <QRCard key={i} slug={restaurant.slug} table={i + 1} name={restaurant.name}/>)}</div>
  </section>;
}
