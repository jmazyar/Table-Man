import React, {useState} from 'react';
import {api, send} from '../lib/api';
import {restaurantUrl} from '../lib/format';
import {useAction} from '../lib/hooks';
import {guestPresets, presetFor} from '../lib/presets';

export default function GuestDesign({me, reload}) {
  const [style, setStyle] = useState(me.hero_style || 'garden');
  const [message, setMessage] = useState(me.hero_message || '');
  const action = useAction();
  const act = (fn, success) => action.run(async () => { await fn(); await reload(); }, success);
  function save(event) {
    event.preventDefault();
    act(() => api('/design', send('PUT', {hero_style: style, hero_color: presetFor(style).color, hero_message: message})), 'Design saved.');
  }
  function upload(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const file = form.elements.photo.files[0];
    if (!file) return;
    const body = new FormData();
    body.append('photo', file);
    act(async () => { await api('/design/image', {method: 'PUT', body}); form.reset(); }, 'Photo uploaded.');
  }
  return <section>
    <p className="eyebrow">YOUR GUEST PAGE</p><h2>Make it yours</h2>
    <p>Customize the welcome area guests see when they open your restaurant link or scan a table QR code.</p>
    {action.message && <p role="status">{action.message}</p>}
    <form className="card settings wide" onSubmit={save}>
      <fieldset className="design-presets">
        <legend>Choose a design</legend>
        <p>Choose a coordinated style for your entire guest page.</p>
        <div className="preset-grid">{guestPresets.map(preset => <button type="button" key={preset.id} className={`preset-option ${style === preset.id ? 'selected' : ''}`} aria-pressed={style === preset.id} onClick={() => setStyle(preset.id)}>
          <span className={`preset-example theme-${preset.id}`}>
            <span className={`preset-swatch hero-style-${preset.id}`} style={{backgroundColor: preset.color}}><span>WELCOME TO</span><strong>{me.name}</strong><small>View menu →</small></span>
            <span className="preset-example-menu"><i/><i/><i/></span>
          </span>
          <strong>{preset.name}</strong><small>{preset.description}</small>
        </button>)}</div>
      </fieldset>
      <label>Welcome message<textarea name="hero_message" maxLength="200" rows="3" required value={message} onChange={e => setMessage(e.target.value)}/></label>
      <button disabled={action.busy}>Save page design</button>
    </form>
    <div className="card settings">
      <h3>Title background photo</h3>
      <p>Choose a JPEG or PNG under 5 MB. A dark overlay keeps the title readable.</p>
      {me.hero_image_url && <img className="hero-preview" src={me.hero_image_url} alt="Current title background"/>}
      <form onSubmit={upload}><label>Choose photo<input name="photo" type="file" accept="image/jpeg,image/png" required/></label><button disabled={action.busy}>Upload photo</button></form>
      {me.hero_image_url && <button className="secondary spaced" disabled={action.busy} onClick={() => act(() => api('/design/image', {method: 'DELETE'}), 'Photo removed.')}>Remove photo</button>}
      <p><a href={restaurantUrl(me.slug)} target="_blank" rel="noreferrer">View guest page</a></p>
    </div>
  </section>;
}
