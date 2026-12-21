import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, download, send} from '../lib/api';
import {useAction, useResource} from '../lib/hooks';
import {markSetup, readSetup} from './Manage';

const today = () => new Date().toISOString().slice(0, 10);

/**
 * A folder on this computer that receives a copy of each daily backup. In a Google Drive,
 * OneDrive or Dropbox folder, their free desktop apps keep the copies in the cloud.
 */
function CloudCopies() {
  const folder = useResource('/installation/backup-folder');
  const action = useAction();
  const data = folder.data;
  if (!data) return folder.error ? null : <div className="card settings"><p role="status">Loading…</p></div>;
  function save(event) {
    event.preventDefault();
    const {folder: path} = Object.fromEntries(new FormData(event.currentTarget));
    action.run(async () => folder.setData(await api('/installation/backup-folder', send('PUT', {folder: path}))),
      path.trim() ? 'Saved. Today\'s backup was copied there, and each new one will be.' : 'Backups are no longer copied.');
  }
  return <form className="card settings" onSubmit={save}>
    <h3>Keep copies in the cloud</h3>
    <p>TableMan saves a backup every day on this computer. If this computer breaks or is stolen, those are gone too.
      Install the free Google Drive, OneDrive or Dropbox app on this computer, make a folder such as "TableMan backups" in it,
      and enter its path here. Each daily backup is then copied there, and the app keeps it in the cloud.</p>
    {data.sqlite ? <>
      <label>Folder<input name="folder" defaultValue={data.folder || ''} key={data.folder || ''} autoComplete="off"
        placeholder="C:\Users\Maria\Google Drive\TableMan backups"/></label>
      <p><small>{data.note}</small></p>
      <p role="status">{action.message}</p>
      <button disabled={action.busy}>Save</button>
    </> : <p>TableMan uses PostgreSQL here: back it up with pg_dump.</p>}
  </form>;
}

/** Saving the whole restaurant to one file, and bringing it back on this or another computer. */
export default function Backup({me, reload}) {
  const save = useAction();
  const restore = useAction();
  const [last, setLast] = useState(() => { const at = readSetup(me).backup_at; return typeof at === 'string' ? at : null; });

  function saveBackup() {
    save.run(async () => {
      await download('/backup', `tableman-${me.slug}-${today()}.json`);
      markSetup(me, 'backup_at', new Date().toISOString());
      setLast(new Date().toISOString());
    }, 'Backup saved to your downloads.');
  }

  async function restoreBackup(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const {file, password} = Object.fromEntries(new FormData(form));
    if (!file?.size) { restore.setMessage('Choose a backup file first.'); return; }
    if (!await ask('Replace everything in this restaurant (menu, orders, bookings, team and settings) with the backup?', {action: 'Restore backup', danger: true})) return;
    restore.run(async () => {
      let backup;
      try { backup = JSON.parse(await file.text()); } catch { throw Error('This is not a TableMan backup file, or the file is damaged.'); }
      await api('/backup', send('POST', {password, backup}));
      form.reset();
      await reload();
    }, 'Backup restored. Team members sign in again on their devices.');
  }

  return <section>
    <p className="eyebrow">YOUR DATA</p><h2>Backup</h2>
    <div className="card settings">
      <h3>Save a backup</h3>
      <p>One file with your settings, guest page, menu and photos, team, orders, bookings and opening hours. Save one every week, and keep a copy on a USB stick or in your cloud storage, not only on this computer.</p>
      <p>{last ? `Last backup from this browser: ${new Date(last).toLocaleString()}.` : 'No backup saved from this browser yet.'}</p>
      <p role="status">{save.message}</p>
      <button type="button" onClick={saveBackup} disabled={save.busy}>Save backup</button>
      <p><small>The file contains guests' names, phone numbers and team sign-ins (passwords are stored scrambled). Keep it as safe as the computer itself.</small></p>
    </div>
    {me.installation_owner && <CloudCopies/>}
    <form className="card settings account-delete" onSubmit={restoreBackup}>
      <h3>Restore a backup</h3>
      <p>Use this after moving TableMan to a new computer, or to undo a mistake. Everything in this restaurant is replaced by the backup. Your own email and password stay as they are.</p>
      <label>Backup file<input name="file" type="file" accept=".json,application/json" required/></label>
      <label>Confirm your password<input name="password" type="password" required autoComplete="current-password"/></label>
      <p role="alert">{restore.message}</p>
      <button className="delete-button" disabled={restore.busy}>Restore backup</button>
    </form>
  </section>;
}
