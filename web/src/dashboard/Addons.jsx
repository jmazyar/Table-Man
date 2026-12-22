import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {useResource} from '../lib/hooks';

/** One add-on: what it does, a large switch, and where to set it up. */
function AddonCard({addon, busy, toggle}) {
  const blocked = addon.needs && !addon.needsOn && !addon.on;
  return <li className={`addon${addon.on ? ' on' : ''}`}>
    <div className="addon-text">
      <strong>{addon.name}</strong>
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
        <ul className="addon-list">{here.map(a => <AddonCard key={a.id} addon={a} busy={busy} toggle={toggle}/>)}</ul>
        {elsewhere.length > 0 && <details className="addon-elsewhere">
          <summary>{data.country ? 'Not offered in your country' : 'Only in some countries'} ({elsewhere.length})</summary>
          <ul className="addon-list">{elsewhere.map(a => <AddonCard key={a.id} addon={a} busy={busy} toggle={toggle}/>)}</ul>
        </details>}
      </div>;
    })}
  </>;
  if (embedded) return body;
  return <section>
    <p className="eyebrow">ADD-ONS</p><h2>Add-ons</h2>
    <p>Turn on what your restaurant uses. Tables, the kitchen, orders, the menu, your team, reports and backups are always there.
      Turning an add-on off hides it for staff and guests; its data is kept, so turning it on again brings everything back.</p>
    {!data.country && me.role !== 'staff' && <p className="qr-notice">Choose your country under <a href="#settings">Settings</a> to see the services offered there.</p>}
    {body}
  </section>;
}
