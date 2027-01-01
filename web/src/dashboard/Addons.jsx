import React, {useRef, useState} from 'react';
import {api, send} from '../lib/api';
import {useResource} from '../lib/hooks';
import '../styles/design.css';

const when = iso => iso ? new Date(iso).toLocaleString([], {dateStyle: 'medium', timeStyle: 'short'}) : null;

/** What an add-on costs, so an owner sees what is free before turning anything on: TableMan
 * charges for none of them, but outside services do. By id where it differs from its group. */
const COSTS = {
  sumup: ['Needs a card reader · fee per payment', true],
  stripe: ['Fee per payment · card readers optional', true],
  checkout: ['Free · card payments through a provider have fees', false],
  kiosk: ['Free · card payments through a provider have fees', false],
  tips: ['Free', false],
};
const GROUP_COSTS = {
  paying: ['Fee per payment', true],
  delivery_apps: ['App and provider fees', true],
  couriers: ['Fee per delivery', true],
  booking_sites: ['Booking site fees', true],
};
const costOf = addon => COSTS[addon.id] || GROUP_COSTS[addon.group] || ['Free', false];

/** A service connected with its own keys: where to get them, the form, and how fetching goes. */
function ServicePanel({addon, setData}) {
  const service = addon.service;
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const form = useRef(null);
  // Services that hand out a one-time code: their sign-in page, for the client ID typed so far.
  const authorize = () => {
    const id = new FormData(form.current).get('client_id')?.toString().trim();
    if (!id) { setMessage('Type the client ID first.'); return; }
    window.open(service.authorize.replace('{client_id}', encodeURIComponent(id)), '_blank', 'noopener');
  };
  async function act(work, done) {
    setBusy(true); setMessage('');
    try { await work(); if (done) setMessage(done); } catch (e) { setMessage(e.message); }
    setBusy(false);
  }
  function connect(event) {
    event.preventDefault();
    const fields = Object.fromEntries(new FormData(event.currentTarget));
    act(async () => { setData(await api(`/addons/${addon.id}/connect`, send('PUT', fields))); setOpen(false); }, `${addon.name} is connected.`);
  }
  const fetchNow = () => act(async () => {
    try {
      const {changed} = await api(`/addons/${addon.id}/sync`, send('POST', {}));
      const things = {orders: ['order', 'orders'], couriers: ['courier', 'couriers']}[service.does] || ['booking', 'bookings'];
      setMessage(changed ? `${changed} ${changed === 1 ? things[0] : things[1]} new or changed.` : 'Nothing new.');
    } finally { setData(await api('/addons')); }
  });
  const disconnect = () => act(async () => setData(await api(`/addons/${addon.id}/connect`, send('DELETE'))), service.does === 'couriers' ? `${addon.name} is disconnected.` : `${addon.name} is disconnected. Its ${service.does === 'orders' ? 'orders' : 'bookings'} stay in TableMan.`);
  return <div className="service-panel">
    {service.connected
      ? <p className="service-status">
          {service.problem ? <span role="alert">Last problem: {service.problem}</span> : <>Connected. {service.checked_at ? `Last fetched ${when(service.checked_at)}.` : ''}</>}
        </p>
      : <p>{service.apply} <a href={service.apply_url} target="_blank" rel="noreferrer">How to get access</a></p>}
    {(open || !service.connected) && <form className="service-form" ref={form} onSubmit={connect}>
      {service.fields.map(f => <label key={f.id}>{f.label}
        <input name={f.id} type={f.secret ? 'password' : 'text'} defaultValue={f.value || ''} autoComplete="off" required maxLength="500"/>
        {f.hint && <small>{f.hint}</small>}
      </label>)}
      {service.authorize && <button type="button" className="secondary" onClick={authorize}>Get the code from {addon.name.match(/\(([^)]+)\)$/)?.[1] || addon.name}</button>}
      <button disabled={busy}>{service.connected ? 'Save' : 'Connect'}</button>
    </form>}
    {service.connected && <div className="service-actions">
      <button type="button" className="secondary" disabled={busy} onClick={fetchNow}>Fetch now</button>
      {!open && <button type="button" className="secondary" disabled={busy} onClick={() => setOpen(true)}>Change keys</button>}
      <button type="button" className="secondary" disabled={busy} onClick={disconnect}>Disconnect</button>
    </div>}
    {message && <p role="status">{message}</p>}
  </div>;
}

/** One add-on: what it does, a large switch, and where to set it up. */
function AddonCard({addon, busy, toggle, setData}) {
  const blocked = addon.needs && !addon.needsOn && !addon.on;
  const [cost, paid] = costOf(addon);
  return <li className={`addon${addon.on ? ' on' : ''}`}>
    <div className="addon-text">
      <strong>{addon.name}</strong>
      <span className={`cost-tag${paid ? ' paid' : ''}`}>{cost}</span>
      <span>{addon.summary}</span>
      {blocked && <small>Needs {addon.needsName}.</small>}
    </div>
    <div className="addon-actions">
      {addon.switch
        ? <button type="button" role="switch" aria-checked={addon.on} className={`addon-switch${addon.on ? ' on' : ''}`}
            disabled={busy || blocked} onClick={() => toggle(addon)} aria-label={`${addon.name}: ${addon.on ? 'on' : 'off'}`}>
            <span aria-hidden="true"/>{addon.on ? 'On' : 'Off'}
          </button>
        : <span className={`addon-state${addon.on ? ' on' : ''}`}>{addon.on ? 'Connected' : 'Not connected'}</span>}
      {addon.setup && (addon.on || !addon.switch) && <a className="button-link secondary-link" href={addon.setup}>{addon.on ? 'Settings' : 'Set up'}</a>}
    </div>
    {addon.service && <ServicePanel addon={addon} setData={setData}/>}
  </li>;
}

/** The parts of TableMan a restaurant turns on when it needs them. `only` limits the page to
 * some groups (Quick start shows the guest features only). */
export default function Addons({me, reload, only, embedded = false}) {
  const {data, error, setData} = useResource('/addons');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  async function toggle(addon) {
    setBusy(true);
    try {
      setData(await api(`/addons/${addon.id}`, send('PUT', {on: !addon.on})));
      setMessage('');
      await reload?.();
    } catch (e) { setMessage(e.message); }
    setBusy(false);
  }
  if (!data) return <p role={error ? 'alert' : 'status'}>{error || 'Loading add-ons…'}</p>;
  const byId = Object.fromEntries(data.addons.map(a => [a.id, a]));
  const addons = data.addons.map(a => ({...a, needsOn: a.needs && byId[a.needs]?.on, needsName: a.needs && byId[a.needs]?.name}));
  const groups = data.groups.filter(g => !only || only.includes(g.id));

  const body = <>
    {message && <p role="alert">{message}</p>}
    {groups.map(group => {
      const list = addons.filter(a => a.group === group.id);
      const here = list.filter(a => a.here || a.on);
      const elsewhere = list.filter(a => !a.here && !a.on);
      return <div className="card addon-group" key={group.id}>
        <h3>{group.title}</h3>
        <p>{group.about}</p>
        <ul className="addon-list">{here.map(a => <AddonCard key={a.id} addon={a} busy={busy} toggle={toggle} setData={setData}/>)}</ul>
        {elsewhere.length > 0 && <details className="addon-elsewhere">
          <summary>{data.country ? 'Not offered in your country' : 'Only in some countries'} ({elsewhere.length})</summary>
          <ul className="addon-list">{elsewhere.map(a => <AddonCard key={a.id} addon={a} busy={busy} toggle={toggle} setData={setData}/>)}</ul>
        </details>}
      </div>;
    })}
  </>;
  if (embedded) return body;
  return <section>
    <p className="eyebrow">ADD-ONS</p><h2>Add-ons</h2>
    <p>Turn on what your restaurant uses. Tables, the kitchen, orders, the menu, your team, reports and backups are always there.
      Turning an add-on off hides it for staff and guests; its data is kept, so turning it on again brings everything back.</p>
    <p className="free-note"><strong>Everything for service is free:</strong> the menu, tables, the kitchen, ordering on your Wi-Fi, and recording cash and card payments.
      The add-ons below are optional. TableMan charges for none of them; the ones marked with fees use an outside service that charges its own.</p>
    {!data.country && me.role !== 'staff' && <p className="qr-notice">Choose your country under <a href="#settings">Settings</a> to see the services offered there.</p>}
    {body}
  </section>;
}
