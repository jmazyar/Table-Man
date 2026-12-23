import React, {useEffect, useRef, useState} from 'react';
import QRCode from 'qrcode';
import {api, send} from '../lib/api';
import {money, restaurantUrl} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {guestLayouts, guestPresets, isRecommended, presetFor, recommendedDesigns} from '../lib/presets';
import {STARTERS, brandOf, exportKit, kitImage, logoColors, staffVars} from '../lib/brand';
import {markSetup} from './Manage';
import '../styles/design.css';

const MODES = [['light', 'Light'], ['dark', 'Dark'], ['auto', "Follow the guest's phone"]];

/**
 * The brand kit: set once, used everywhere. Logo, main colour (a colour style or the restaurant's
 * own), light or dark, the guest page layout and welcome, with a live preview of the guest page,
 * a receipt, the checkout screen and a printed table code.
 */
export default function GuestDesign({me, reload}) {
  const [style, setStyle] = useState(me.hero_style || 'garden');
  const [layout, setLayout] = useState(me.guest_layout || 'classic');
  const [message, setMessage] = useState(me.hero_message || '');
  const [own, setOwn] = useState(Boolean(me.brand_color));
  const [color, setColor] = useState(me.brand_color || presetFor(me.hero_style || 'garden').color);
  const [mode, setMode] = useState(me.brand_mode || 'light');
  const [suggested, setSuggested] = useState([]);
  // The full lists are folded away, unless the saved design is not one of the recommended ones:
  // then the owner sees their own choice straight away.
  const [more, setMore] = useState(() => !isRecommended(me.hero_style || 'garden', me.guest_layout || 'classic', Boolean(me.brand_color)));
  const menu = useResource('/menu');
  const action = useAction();
  const act = (fn, success) => action.run(async () => { await fn(); await reload(); }, success);

  // Colours from the logo, to pick with a tap.
  useEffect(() => {
    if (!me.logo_url) { setSuggested([]); return; }
    logoColors(me.logo_url).then(setSuggested).catch(() => setSuggested([]));
  }, [me.logo_url]);

  const draft = {...me, hero_style: style, guest_layout: layout, hero_message: message, brand_color: own ? color : null, brand_mode: mode};

  function start(starter) {
    setStyle(starter.hero_style); setLayout(starter.guest_layout); setOwn(true); setColor(starter.brand_color); setMode(starter.brand_mode);
    if (!message.trim() || STARTERS.some(s => s.message === message) || message === me.hero_message) setMessage(starter.message);
  }
  function pickColor(value) { setOwn(true); setColor(value); }
  function pickStyle(id) { setOwn(false); setStyle(id); }
  function pickDesign(design) { setOwn(false); setStyle(design.hero_style); setLayout(design.guest_layout); }

  function save(event) {
    event.preventDefault();
    act(async () => {
      await api('/design', send('PUT', {
        hero_style: style, guest_layout: layout, hero_message: message,
        hero_color: own ? color : presetFor(style).color, brand_color: own ? color : '', brand_mode: mode,
      }));
      markSetup(me, 'design').catch(() => {});
    }, 'Brand kit saved. Every page uses it now.');
  }
  function upload(path, success) {
    return event => {
      const input = event.currentTarget;
      const file = input.files[0];
      if (!file) return;
      const body = new FormData();
      body.append('photo', file);
      act(async () => { await api(path, {method: 'PUT', body}); input.value = ''; }, success);
    };
  }

  async function saveKit() {
    const text = JSON.stringify(await exportKit(me));
    const name = `${me.slug}-brand-kit.json`;
    if (window.TableManScreen) { let binary = ''; new TextEncoder().encode(text).forEach(byte => { binary += String.fromCharCode(byte); }); window.TableManScreen.save(name, 'application/json', btoa(binary)); return; }
    const url = URL.createObjectURL(new Blob([text], {type: 'application/json'}));
    const link = Object.assign(document.createElement('a'), {href: url, download: name});
    document.body.append(link); link.click(); link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  function loadKit(event) {
    const input = event.currentTarget;
    const file = input.files[0];
    if (!file) return;
    act(async () => {
      let kit;
      try { kit = JSON.parse(await file.text()); } catch { kit = null; }
      if (!kit?.tableman_brand_kit) throw Error('This is not a TableMan brand kit file.');
      const kitStyle = guestPresets.some(p => p.id === kit.hero_style) ? kit.hero_style : 'garden';
      const kitColor = /^#[0-9a-f]{6}$/i.test(kit.brand_color || '') ? kit.brand_color : '';
      await api('/design', send('PUT', {
        hero_style: kitStyle, guest_layout: kit.guest_layout || 'classic', hero_message: kit.hero_message || message,
        hero_color: kitColor || presetFor(kitStyle).color, brand_color: kitColor, brand_mode: kit.brand_mode || 'light',
      }));
      for (const [data, path] of [[kit.logo, '/design/logo'], [kit.photo, '/design/image']]) {
        const picture = await kitImage(data);
        if (!picture) continue;
        const body = new FormData();
        body.append('photo', picture);
        await api(path, {method: 'PUT', body});
      }
      setStyle(kitStyle); setLayout(kit.guest_layout || 'classic'); setMessage(kit.hero_message || message);
      setOwn(Boolean(kitColor)); if (kitColor) setColor(kitColor); setMode(kit.brand_mode || 'light');
      input.value = '';
    }, 'Brand kit loaded.');
  }

  return <section className="brand-kit">
    <p className="eyebrow">BRAND KIT</p><h2>Your brand, everywhere</h2>
    <p>Set it once. Your guest page, ordering and bookings, receipts, the checkout screen, printed QR codes, the buttons on staff screens and the home screen icons all follow it.</p>
    {action.message && <p role="status">{action.message}</p>}
    <div className="brand-layout">
      <div>
        <div className="card settings wide">
          <h3>Start from</h3>
          <p>Fills in everything below for your kind of place. Change anything afterwards.</p>
          <div className="starters">{STARTERS.map(starter => <button type="button" key={starter.id} className="secondary starter" onClick={() => start(starter)}>
            <span className="starter-swatch" style={{background: starter.brand_color}}/>{starter.name}
          </button>)}</div>
        </div>

        <div className="card settings wide">
          <h3>Logo</h3>
          <p>A JPEG or PNG under 5 MB; a square logo on a plain background works best. It shows on your pages, receipts and printed codes, and becomes the icon on phones and tablets.</p>
          {me.logo_url && <img className="brand-logo" src={me.logo_url} alt="Your logo"/>}
          <label>{me.logo_url ? 'Choose another logo' : 'Choose your logo'}<input type="file" accept="image/jpeg,image/png" disabled={action.busy}
            onChange={upload('/design/logo', 'Logo saved.')}/></label>
          {me.logo_url && <button type="button" className="secondary spaced" disabled={action.busy} onClick={() => act(() => api('/design/logo', {method: 'DELETE'}), 'Logo removed.')}>Remove logo</button>}
        </div>

        <form className="card settings wide" onSubmit={save}>
          <fieldset className="design-presets">
            <legend>Recommended designs</legend>
            <p>Each one works with your logo, photo and menu. The preview shows your page as guests see it.</p>
            <div className="design-picks">{recommendedDesigns.map(design => {
              const chosen = !own && style === design.hero_style && layout === design.guest_layout;
              return <button type="button" key={design.id} className={`design-pick${chosen ? ' selected' : ''}`} aria-pressed={chosen} onClick={() => pickDesign(design)}>
                <span className={`layout-example layout-${design.guest_layout} theme-${design.hero_style}`} aria-hidden="true">
                  <span className="layout-example-hero" style={{backgroundColor: presetFor(design.hero_style).color}}><b>{me.name}</b></span>
                  <span className="layout-example-menu">{[1, 2, 3, 4].map(n => <span key={n}><i/><em/></span>)}</span>
                </span>
                <strong>{design.name}</strong><small>{design.description}</small>
              </button>;
            })}</div>
          </fieldset>
          <fieldset className="design-presets">
            <legend>Main colour</legend>
            <div className="choice-row">
              <button type="button" className={own ? 'secondary' : ''} aria-pressed={!own} onClick={() => setOwn(false)}>A colour style</button>
              <button type="button" className={own ? '' : 'secondary'} aria-pressed={own} onClick={() => setOwn(true)}>Your own colour</button>
            </div>
            {!own && <p>Now: <strong>{presetFor(style).name}</strong>. All {guestPresets.length} colour styles are under More designs.</p>}
            {own && <div className="own-colour">
              {suggested.length > 0 && <><p>From your logo:</p>
                <div className="swatches">{suggested.map(value => <button type="button" key={value} className="swatch" style={{background: value}}
                  aria-label={`Use ${value}`} aria-pressed={color === value} onClick={() => pickColor(value)}/>)}</div></>}
              <label className="inline-label">Colour<input type="color" value={color} onChange={e => pickColor(e.target.value)}/>
                <input className="hex" value={color} maxLength="7" pattern="#[0-9a-fA-F]{6}" aria-label="Colour code"
                  onChange={e => /^#[0-9a-f]{6}$/i.test(e.target.value) ? pickColor(e.target.value) : setColor(e.target.value)}/></label>
              <p>TableMan makes every shade from it and keeps text readable.</p>
              <label>Pages<select value={mode} onChange={e => setMode(e.target.value)}>
                {MODES.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
              </select></label>
            </div>}
          </fieldset>
          <details className="more-designs" open={more} onToggle={event => setMore(event.currentTarget.open)}>
            <summary>More designs</summary>
            <fieldset className="design-presets">
              <legend>Colour styles</legend>
              <p>A coordinated colour style with its own pattern.{own ? ' Choosing one replaces your own colour.' : ''}</p>
              <div className="preset-grid">{guestPresets.map(preset => {
                const chosen = !own && style === preset.id;
                return <button type="button" key={preset.id} className={`preset-option ${chosen ? 'selected' : ''}`} aria-pressed={chosen} onClick={() => pickStyle(preset.id)}>
                  <span className={`preset-example theme-${preset.id}`}>
                    <span className={`preset-swatch hero-style-${preset.id}`} style={{backgroundColor: preset.color}}><span>WELCOME TO</span><strong>{me.name}</strong><small>View menu →</small></span>
                    <span className="preset-example-menu"><i/><i/><i/></span>
                  </span>
                  <strong>{preset.name}</strong><small>{preset.description}</small>
                </button>;
              })}</div>
            </fieldset>
            <fieldset className="design-presets">
              <legend>Look of the guest page</legend>
              <p>How the page is laid out, its type and how dishes are shown. Every look works with every colour.</p>
              <div className="preset-grid layout-grid">{guestLayouts.map(option => <button type="button" key={option.id} className={`preset-option ${layout === option.id ? 'selected' : ''}`} aria-pressed={layout === option.id} onClick={() => setLayout(option.id)}>
                <span className={`layout-example layout-${option.id} theme-${style}`} aria-hidden="true">
                  <span className="layout-example-hero" style={{backgroundColor: own ? brandOf(draft).hero : presetFor(style).color}}><b>{me.name}</b></span>
                  <span className="layout-example-menu">{[1, 2, 3, 4].map(n => <span key={n}><i/><em/></span>)}</span>
                </span>
                <strong>{option.name}</strong><small>{option.description}</small>
              </button>)}</div>
            </fieldset>
          </details>
          <label>Welcome message<textarea name="hero_message" maxLength="200" rows="3" required value={message} onChange={e => setMessage(e.target.value)}/></label>
          <button disabled={action.busy}>Save brand kit</button>
        </form>

        <div className="card settings">
          <h3>Title background photo</h3>
          <p>Choose a JPEG or PNG under 5 MB. A dark overlay keeps the title readable.</p>
          {me.hero_image_url && <img className="hero-preview" src={me.hero_image_url} alt="Current title background"/>}
          <label>{me.hero_image_url ? 'Choose another photo' : 'Choose photo'}<input type="file" accept="image/jpeg,image/png" disabled={action.busy}
            onChange={upload('/design/image', 'Photo uploaded.')}/></label>
          {me.hero_image_url && <button className="secondary spaced" disabled={action.busy} onClick={() => act(() => api('/design/image', {method: 'DELETE'}), 'Photo removed.')}>Remove photo</button>}
          <p><a href={restaurantUrl(me.slug)} target="_blank" rel="noreferrer">View guest page</a></p>
        </div>

        <div className="card settings">
          <h3>Use it somewhere else</h3>
          <p>One file with the logo, photo, colours, look and welcome message: load it at another restaurant of yours or on a new computer. Save the kit above first.</p>
          <div className="guest-actions">
            <button type="button" className="secondary" disabled={action.busy} onClick={() => action.run(saveKit, 'Brand kit file saved.')}>Save brand kit file</button>
            <label className="button-link secondary-link file-button">Load a brand kit file<input type="file" accept="application/json,.json" disabled={action.busy} onChange={loadKit}/></label>
          </div>
        </div>
      </div>
      <BrandPreview restaurant={draft} menu={menu.data}/>
    </div>
  </section>;
}

const PREVIEWS = [['guest', 'Guest page'], ['receipt', 'Receipt'], ['checkout', 'Checkout'], ['qr', 'QR card']];

/** Shown while the menu is empty, so the preview still has something to show. */
const SAMPLE_DISHES = [
  {id: 'soup', name: 'Tomato soup', description: 'Slow-roasted tomatoes and basil.', price: 650, category: 'Starters'},
  {id: 'risotto', name: 'Risotto', description: 'Wild mushrooms and parmesan.', price: 1450, category: 'Mains'},
];

/** The brand kit not yet saved, on each kind of page, with the restaurant's own dishes and
 * contact details where it has them, so the owner judges the design on their real page. */
function BrandPreview({restaurant, menu}) {
  const [shown, setShown] = useState('guest');
  const [dark, setDark] = useState(false);
  const qr = useRef(null);
  const brand = brandOf(restaurant, dark);
  const staff = staffVars(restaurant, true);
  const logo = restaurant.logo_url && <img className="brand-logo small" src={restaurant.logo_url} alt=""/>;
  useEffect(() => {
    if (shown === 'qr' && qr.current) QRCode.toCanvas(qr.current, restaurantUrl(restaurant.slug, 4), {width: 150, margin: 1});
  }, [shown, restaurant.slug]);
  const price = value => money(value, restaurant.currency || 'EUR');
  const own = (menu || []).filter(item => item.available).slice(0, 4);
  const sample = own.length === 0;
  const dishes = sample ? SAMPLE_DISHES : own;
  // Grouped like the guest page, keeping the menu's order.
  const categories = [...new Set(dishes.map(item => item.category?.trim() || 'Other'))];
  const billed = dishes.slice(0, 2);
  const total = billed.reduce((sum, item) => sum + item.price, 0);
  const contact = restaurant.address || restaurant.phone;
  const minimal = restaurant.guest_layout === 'minimal';
  return <aside className="brand-preview" aria-label="Preview">
    <div className="choice-row">{PREVIEWS.map(([id, label]) => <button type="button" key={id} className={shown === id ? '' : 'secondary'} aria-pressed={shown === id} onClick={() => setShown(id)}>{label}</button>)}</div>
    {shown === 'guest' && <>
      {restaurant.brand_color && restaurant.brand_mode === 'auto' && <label className="inline-label"><input type="checkbox" checked={dark} onChange={e => setDark(e.target.checked)}/> On a phone set to dark</label>}
      <div className={`preview-frame guest theme-${brand.theme} layout-${restaurant.guest_layout}${brand.dark ? ' guest-dark' : ''}`} style={brand.vars}>
        <div className={`guest-hero hero-style-${brand.pattern}`} style={minimal ? undefined : {
          backgroundColor: brand.hero,
          // As on the guest page: the photo under a dark overlay, in place of the style's pattern.
          ...(restaurant.hero_image_url ? {backgroundImage: `linear-gradient(90deg, rgba(10, 25, 16, .82), rgba(10, 25, 16, .45)), url("${restaurant.hero_image_url}")`, backgroundSize: 'cover', backgroundPosition: 'center'} : {}),
        }}>
          <div>{restaurant.logo_url && <img className="guest-logo" src={restaurant.logo_url} alt=""/>}
            <p className="eyebrow">WELCOME TO</p><h1>{restaurant.name}</h1><p>{restaurant.hero_message}</p>
            {contact && <p className="guest-contact">{[restaurant.address, restaurant.phone].filter(Boolean).join(' · ')}</p>}</div>
        </div>
        {categories.length > 1 && <div className="category-chips">{categories.map(c => <span key={c} className="table-pill">{c}</span>)}</div>}
        {categories.map(category => <div key={category} className="preview-category">
          <h3>{category}</h3>
          {dishes.filter(item => (item.category?.trim() || 'Other') === category).map(item => <div key={item.id} className="card preview-dish">
            {item.photo_url && <img className="preview-dish-photo" src={item.photo_url} alt=""/>}
            <div><strong>{item.name}</strong>{item.description && <small>{item.description}</small>}</div><span>{price(item.price)}</span><button type="button" className="add-button">Add</button>
          </div>)}
        </div>)}
        <button type="button">Send order</button>
      </div>
      <p className="preview-note">
        {sample ? <>Sample dishes: <a href="#menu">add your menu</a> to see your own here. </> : 'Your first dishes, as guests see them. '}
        {contact ? <a href="#settings">Change contact details in Settings</a> : <><a href="#settings">Add your address and phone number in Settings</a> to show them to guests.</>}
      </p>
    </>}
    {shown === 'receipt' && <div className="preview-frame plain-frame" style={staff}>
      <article className="receipt">
        <div className="receipt-head">{restaurant.logo_url && <img className="brand-logo" src={restaurant.logo_url} alt=""/>}<h2>{restaurant.name}</h2>
          {restaurant.address && <p>{restaurant.address}</p>}{restaurant.phone && <p>{restaurant.phone}</p>}<p>Receipt 128 · Table 4</p></div>
        <table><tbody>{billed.map(item => <tr key={item.id}><td>1 × {item.name}</td><td>{price(item.price)}</td></tr>)}</tbody>
          <tfoot><tr><th>Total</th><th>{price(total)}</th></tr></tfoot></table>
        <p className="receipt-thanks">Thank you!</p>
      </article>
      <button type="button">Print or save</button>
    </div>}
    {shown === 'checkout' && <div className="preview-frame plain-frame" style={staff}>
      <div className="checkout-bar"><strong className="checkout-title">{logo}Pay here</strong></div>
      <p>Choose your table to pay:</p>
      <div className="preview-tiles"><button type="button">Table 4 · {price(total)}</button><button type="button" className="secondary">Table 7 · {price(3880)}</button></div>
    </div>}
    {shown === 'qr' && <div className="preview-frame plain-frame">
      <figure className="preview-qr" style={{borderColor: staff['--accent']}}>
        {restaurant.logo_url && <img className="print-logo" src={restaurant.logo_url} alt=""/>}
        <figcaption style={{color: staff['--accent']}}>{restaurant.name} · Table 4</figcaption>
        <canvas ref={qr}/>
      </figure>
    </div>}
  </aside>;
}
