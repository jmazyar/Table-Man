import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';

const roles = {manager: 'Manager: everything except team and account', staff: 'Staff: tables, kitchen, service, orders and reservations'};

/** Owner-only team management. */
export default function Staff() {
  const team = useResource('/staff');
  const [editing, setEditing] = useState(null);
  const {busy, message, run} = useAction();
  const act = (fn, success) => run(async () => { await fn(); await team.reload(); }, success);

  function add(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = Object.fromEntries(new FormData(form));
    act(async () => { await api('/staff', send('POST', values)); form.reset(); }, `${values.name} can now sign in with ${values.email}.`);
  }
  async function resetPassword(member) {
    const password = await ask(`New password for ${member.name} (at least 8 characters). They will be signed out everywhere.`,
      {action: 'Change password', input: {type: 'text', label: 'New password', minLength: 8, maxLength: 72}});
    if (password) act(() => api(`/staff/${member.id}/password`, send('PUT', {password})), 'Password changed. Share it with them privately.');
  }

  return <section>
    <p className="eyebrow">YOUR TEAM</p><h2>Team accounts</h2>
    <p>Give each person their own sign-in. Removing an account or changing its password signs that person out immediately.</p>
    {(message || team.error) && <p role="status">{message || team.error}</p>}
    <div className="grid">
      <div className="card">
        {!team.data ? <p role="status">Loading team…</p> : team.data.length ? team.data.map(member => <div className="item" key={member.id}>
          {editing === member.id
            ? <form className="menu-editor" onSubmit={e => { e.preventDefault(); const values = Object.fromEntries(new FormData(e.currentTarget)); act(async () => { await api(`/staff/${member.id}`, send('PUT', values)); setEditing(null); }, 'Saved.'); }}>
              <label>Name<input name="name" defaultValue={member.name} required maxLength="120"/></label>
              <label>Role<select name="role" defaultValue={member.role}>{Object.entries(roles).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
              <div className="guest-actions"><button disabled={busy}>Save</button><button type="button" className="secondary" onClick={() => setEditing(null)}>Cancel</button></div>
            </form>
            : <>
              <div><strong>{member.name}</strong><p>{member.email} · {member.role === 'manager' ? 'Manager' : 'Staff'}</p></div>
              <div className="item-actions">
                <button className="text" onClick={() => setEditing(member.id)}>Edit</button>
                <button className="text" disabled={busy} onClick={() => resetPassword(member)}>Set password</button>
                <button className="text danger" disabled={busy} onClick={async () => { if (await ask(`Remove ${member.name}'s account?`, {action: 'Remove', danger: true})) act(() => api(`/staff/${member.id}`, {method: 'DELETE'}), 'Account removed.'); }}>Remove</button>
              </div>
            </>}
        </div>) : <p>No team accounts yet. Only you can sign in.</p>}
      </div>
      <form className="card" onSubmit={add}>
        <h3>Add a team member</h3>
        <label>Name<input name="name" required maxLength="120"/></label>
        <label>Email<input name="email" type="email" required maxLength="200" autoComplete="off"/></label>
        <label>Temporary password<input name="password" type="password" minLength="8" maxLength="72" required autoComplete="new-password"/></label>
        <label>Role<select name="role" defaultValue="staff">{Object.entries(roles).map(([id, label]) => <option key={id} value={id}>{label}</option>)}</select></label>
        <button disabled={busy}>Add account</button>
        <small>They can change the password after signing in, or use "Forgot your password?" if email is configured.</small>
      </form>
    </div>
  </section>;
}
