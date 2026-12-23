import React, {useState} from 'react';
import {isLocalAddress, restaurantUrl} from '../lib/format';
import {api, send} from '../lib/api';
import {useResource} from '../lib/hooks';

/** Marks a checklist step done for the whole restaurant, on every device. The TableMan server
 * counts what it can see itself (dishes, orders, hours, team); these are the steps it cannot. */
export function markSetup(me, step, done = true) {
  return api('/setup', send('PUT', {step, done}));
}

/** Everything that is not needed during service, as large tiles in a few groups. */
export default function Manage({me, pages, groups}) {
  const tile = ([id, label, , hint]) => <a key={id} className="manage-tile" href={`#${id}`}><strong>{label}</strong><span>{hint}</span></a>;
  const grouped = groups.flatMap(([, ids]) => ids);
  const sections = [...groups, ['Other', pages.map(([id]) => id).filter(id => !grouped.includes(id))]]
    .map(([title, ids]) => [title, ids.map(id => pages.find(page => page[0] === id)).filter(Boolean)])
    .filter(([, list]) => list.length);
  return <section>
    <p className="eyebrow">MANAGE</p><h2>Set up and run your restaurant</h2>
    {me.role !== 'staff' && <SetupChecklist me={me}/>}
    {sections.map(([title, list]) => <div key={title} className="manage-group">
      <h3>{title}</h3>
      <div className="manage-grid">{list.map(tile)}</div>
    </div>)}
  </section>;
}

/** What a new restaurant needs before its first guests: four essential steps, then optional ones.
 * Done steps come from the restaurant's data where TableMan can see them, and are otherwise marked
 * by hand; both are kept with the restaurant, so every device shows the same list. */
export function SetupChecklist({me, compact = false}) {
  const setup = useResource('/setup');
  const [progress, setProgress] = useState(null);
  const [failed, setFailed] = useState('');
  const data = progress || setup.data;
  if (!data) return null;
  const marked = data.marked || {};
  const mark = async (step, done = true) => {
    try { setProgress(await markSetup(me, step, done)); setFailed(''); } catch (e) { setFailed(e.message); }
  };

  const essential = [
    {id: 'details', label: 'Check your restaurant details', hint: 'Name, number of tables, country and currency.', href: '#settings',
      done: Boolean(marked.details) || Boolean(me.country_code)},
    {id: 'menu', label: 'Add your first dish', hint: 'With a category and a price. Photos can come later.', href: '#menu', done: data.dishes > 0},
    {id: 'test_order', label: 'Place a test order', hint: 'Open your guest page, order something and watch it arrive under Kitchen. Cancel it afterwards.',
      href: restaurantUrl(me.slug, 1), external: true, done: Boolean(marked.test_order) || data.orders > 0},
    {id: 'qr', label: 'Print the table QR codes', hint: 'Under Links & QR. Put one on each table.', href: '#tables', done: Boolean(marked.qr)},
  ];
  const optional = [
    me.reservations_enabled && {id: 'hours', label: 'Set your opening hours', hint: 'Guests then book from free times only.', href: '#settings', done: data.hours > 0},
    {id: 'design', label: 'Set up your brand kit', hint: 'Your logo, colour and look, once, for every guest page, receipt and printed code.', href: '#design',
      done: Boolean(marked.design) || Boolean(me.logo_url || me.brand_color) || (me.guest_layout || 'classic') !== 'classic' || (me.hero_style || 'garden') !== 'garden'},
    {id: 'devices', label: 'Open TableMan on a tablet or phone', hint: 'Scan the code at the top of Links & QR with the device.', href: '#tables',
      done: Boolean(marked.devices) || !isLocalAddress()},
    me.role === 'owner' && {id: 'team', label: 'Add your team', hint: 'Each person gets their own sign-in.', href: '#staff', done: Boolean(marked.team) || data.team > 0},
    me.role === 'owner' && {id: 'backup', label: 'Save your first backup', hint: 'One file with everything. Keep a copy away from this computer.', href: '#backup',
      done: Boolean(marked.backup)},
  ].filter(Boolean);
  const done = essential.filter(step => step.done).length;
  const ready = done === essential.length;
  if (marked.hidden || (compact && ready)) return null;

  if (compact) return <a className="card setup-banner" href="#start">
    <strong>Getting ready for service: {done} of {essential.length} done</strong><span>Continue setup →</span>
  </a>;

  const list = steps => <ol className="setup-steps">
    {steps.map(step => <li key={step.id} className={step.done ? 'done' : ''}>
      <span className="setup-mark" aria-hidden="true">{step.done ? '✓' : ''}</span>
      <div><a href={step.href} {...(step.external ? {target: '_blank', rel: 'noreferrer'} : {})}>{step.label}</a>
        <small>{step.hint}</small></div>
      {!step.done && <button type="button" className="text" aria-label={`Mark done: ${step.label}`} onClick={() => mark(step.id)}>Mark done</button>}
      <span className="visually-hidden">{step.done ? 'Done' : 'Not done yet'}</span>
    </li>)}
  </ol>;
  const optionalDone = optional.filter(step => step.done).length;

  return <div className="card setup">
    <div className="sectionhead">
      <div><h3>Ready for service</h3><p>{ready ? 'The essentials are done. You are ready for your first guests.' : `${done} of ${essential.length} essential steps done.`}</p></div>
      <div className="setup-actions">
        {!ready && <a className="button-link" href="#start">Quick start</a>}
        <button type="button" className="text" onClick={() => mark('hidden')}>Hide this list</button>
      </div>
    </div>
    {failed && <p role="alert">{failed}</p>}
    {list(essential)}
    <details className="setup-optional" open={ready}>
      <summary>When you have time: {optionalDone} of {optional.length} done</summary>
      {list(optional)}
    </details>
    {!me.email_enabled && <p className="qr-notice">Email is not set up, so guests get no confirmation emails and password resets appear in the TableMan window. {me.installation_owner ? <>Set up a free email account under <a href="#settings">Settings → Email</a>.</> : 'The person who set up TableMan can turn on email under Settings.'}</p>}
  </div>;
}
