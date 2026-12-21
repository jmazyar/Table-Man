import React, {useState} from 'react';
import {isLocalAddress, restaurantUrl} from '../lib/format';
import {useResource} from '../lib/hooks';

/** Setup progress kept in this browser, for steps the server cannot see (such as printing). */
const flagsKey = me => `tableman_setup_${me.id}`;
export function readSetup(me) {
  try { return JSON.parse(localStorage.getItem(flagsKey(me))) || {}; } catch { return {}; }
}
export function markSetup(me, step, value = true) {
  localStorage.setItem(flagsKey(me), JSON.stringify({...readSetup(me), [step]: value}));
}

/** Everything that is not needed during service, as large tiles. */
export default function Manage({me, pages}) {
  return <section>
    <p className="eyebrow">MANAGE</p><h2>Set up and run your restaurant</h2>
    {me.role !== 'staff' && <SetupChecklist me={me}/>}
    <div className="manage-grid">
      {pages.map(([id, label, , hint]) => <a key={id} className="manage-tile" href={`#${id}`}><strong>{label}</strong><span>{hint}</span></a>)}
    </div>
  </section>;
}

/** Steps a new restaurant needs before its first service. Done steps come from the restaurant's
 * data where possible; the rest are remembered in this browser. */
export function SetupChecklist({me, compact = false}) {
  const menu = useResource('/menu');
  const settings = useResource('/reservation-settings');
  const team = useResource(me.role === 'owner' ? '/staff' : null);
  const [flags, setFlags] = useState(() => readSetup(me));
  const mark = step => { markSetup(me, step); setFlags(readSetup(me)); };
  if (!menu.data || !settings.data) return null;

  const steps = [
    {id: 'details', label: 'Check your restaurant details', hint: 'Name, number of tables, country, currency and what guests can do.', href: '#settings',
      done: flags.details || Boolean(me.country_code)},
    {id: 'hours', label: 'Set your opening hours', hint: 'Guests then book from free times only.', href: '#settings',
      done: !me.reservations_enabled || settings.data.hours.length > 0},
    {id: 'menu', label: 'Add your dishes', hint: 'With categories and prices; photos are optional.', href: '#menu', done: menu.data.length > 0},
    {id: 'design', label: 'Choose a design for your guest page', hint: 'A layout (menu card, photo grid, bold, minimal…) and colours.', href: '#design',
      done: Boolean(flags.design) || (me.guest_layout || 'classic') !== 'classic' || (me.hero_style || 'garden') !== 'garden'},
    {id: 'guest', label: 'Look at your guest page', hint: 'See what guests see when they scan a table code.', href: restaurantUrl(me.slug), external: true,
      done: Boolean(flags.guest)},
    {id: 'qr', label: 'Print the table QR codes', hint: 'Under Links & QR. Put one on each table.', href: '#tables', done: Boolean(flags.qr)},
    {id: 'devices', label: 'Open TableMan on a tablet or phone', hint: 'Scan the code at the top of Links & QR with the device.', href: '#tables',
      done: Boolean(flags.devices) || !isLocalAddress()},
  ];
  if (me.role === 'owner') steps.push({id: 'team', label: 'Add your team', hint: 'Each person gets their own sign-in. Optional.', href: '#staff',
    done: Boolean(flags.team) || (team.data || []).length > 0},
  {id: 'backup_at', label: 'Save your first backup', hint: 'One file with everything. Keep a copy away from this computer.', href: '#backup',
    done: Boolean(flags.backup_at)});
  const done = steps.filter(step => step.done).length;
  if (flags.hidden || (compact && done === steps.length)) return null;

  if (compact) return <a className="card setup-banner" href="#manage">
    <strong>Getting ready for service: {done} of {steps.length} done</strong><span>Continue setup →</span>
  </a>;

  return <div className="card setup">
    <div className="sectionhead">
      <div><h3>Ready for service</h3><p>{done === steps.length ? 'All done. You are ready for your first guests.' : `${done} of ${steps.length} steps done.`}</p></div>
      <button type="button" className="text" onClick={() => mark('hidden')}>Hide this list</button>
    </div>
    <ol className="setup-steps">
      {steps.map(step => <li key={step.id} className={step.done ? 'done' : ''}>
        <span className="setup-mark" aria-hidden="true">{step.done ? '✓' : ''}</span>
        <div><a href={step.href} {...(step.external ? {target: '_blank', rel: 'noreferrer', onClick: () => mark(step.id)} : {})}>{step.label}</a>
          <small>{step.hint}</small></div>
        {!step.done && <button type="button" className="text" onClick={() => mark(step.id)}>Mark done</button>}
        <span className="visually-hidden">{step.done ? 'Done' : 'Not done yet'}</span>
      </li>)}
    </ol>
    {!me.email_enabled && <p className="qr-notice">Email is not set up, so guests get no confirmation emails and password resets appear in the TableMan window. {me.installation_owner ? <>Set up a free email account under <a href="#settings">Settings → Email</a>.</> : 'The person who set up TableMan can turn on email under Settings.'}</p>}
  </div>;
}
