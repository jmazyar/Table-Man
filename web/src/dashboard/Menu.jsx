import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {direction, money, priceInput, translator} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import {useDragDrop} from '../lib/drag';
import {printOnly} from '../lib/print';
import MenuEditor from './MenuEditor';
import MenuLanguages from './MenuLanguages';
import MenuPaste from './MenuPaste';

/** Prints only the paper menu on the page. */
const printMenu = () => printOnly('menu');

/** A paper menu from the same dishes, in any of the menu's languages, to print or save as PDF. */
function PaperMenu({restaurant, items, languages, onClose}) {
  const [lang, setLang] = useState(languages?.base || 'en');
  const [soldOut, setSoldOut] = useState(false);
  const t = translator(languages, lang);
  const shown = items.filter(item => soldOut || item.available);
  const categories = [...new Set(shown.map(item => item.category?.trim() || ''))];
  const codes = languages ? [languages.base, ...languages.extra] : [];
  return <div className="card paper-menu-panel">
    <div className="sectionhead">
      <h3>Print the menu</h3>
      <div className="guest-actions">
        {codes.length > 1 && <label>Language<select value={lang} onChange={e => setLang(e.target.value)}>
          {codes.map(code => <option key={code} value={code}>{languages.names[code] || code}</option>)}
        </select></label>}
        <label className="delivery-toggle"><input type="checkbox" checked={soldOut} onChange={e => setSoldOut(e.target.checked)}/> Include sold-out dishes</label>
        <button type="button" onClick={printMenu}>Print or save as PDF</button>
        <button type="button" className="secondary" onClick={onClose}>Close</button>
      </div>
    </div>
    <article className="paper-menu" lang={lang} dir={direction(lang)}>
      <h1>{restaurant.name}</h1>
      {categories.map(category => <section key={category}>
        {category && <h2>{t.category(category)}</h2>}
        {shown.filter(item => (item.category?.trim() || '') === category).map(item => <div className="paper-dish" key={item.id}>
          <div>
            <strong>{t.name(item)}</strong>
            {t.description(item) && <p>{t.description(item)}</p>}
            {t.allergens(item) && <small>{t.allergens(item)}</small>}
          </div>
          <span>{money(item.price, restaurant.currency)}</span>
        </div>)}
      </section>)}
    </article>
  </div>;
}

/** Menu management. Staff can only mark dishes available or sold out. */
export default function Menu({restaurant, canEdit}) {
  const menu = useResource('/menu');
  const languages = useResource('/menu/languages');
  const [editing, setEditing] = useState(null);
  const [paper, setPaper] = useState(false);
  const {busy, message, run} = useAction();
  const act = (action, success) => run(async () => { await action(); await menu.reload(); }, success);
  const uploadPhoto = (id, file) => {
    const body = new FormData();
    body.append('photo', file);
    act(() => api(`/menu/${id}/photo`, {method: 'PUT', body}), 'Photo saved.');
  };

  function add(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = new FormData(form);
    const photo = fields.get('photo');
    const item = {name: fields.get('name'), description: fields.get('description'), category: fields.get('category'),
      allergens: fields.get('allergens'), price: Math.round(Number(fields.get('price')) * 100), barcode: fields.get('barcode')};
    const body = new FormData();
    body.append('item', new Blob([JSON.stringify(item)], {type: 'application/json'}));
    if (photo?.size) body.append('photo', photo);
    act(async () => { await api('/menu', {method: 'POST', body}); form.reset(); }, 'Item added.');
  }

  const items = menu.data || [];
  // Dragging a dish onto another puts it in that dish's place.
  const {source, zone, ghost} = useDragDrop((id, target) => {
    const order = items.map(item => item.id).filter(item => item !== id);
    order.splice(order.indexOf(Number(target)) + (items.findIndex(i => i.id === id) < items.findIndex(i => i.id === Number(target)) ? 1 : 0), 0, id);
    menu.setData(order.map(item => items.find(i => i.id === item)));
    act(() => api('/menu/order', send('PUT', {ids: order})));
  });
  const categories = [...new Set(items.map(item => item.category?.trim()).filter(Boolean))];
  return <section>
    <p className="eyebrow">YOUR OFFERING</p><h2>Menu</h2>
    {!canEdit && <p>Mark dishes as sold out or available again. A manager or the owner can change the menu.</p>}
    {canEdit && items.length > 1 && <p className="hint">Drag a dish to change its place on the menu (on a touch screen, hold it first), or use the arrows.</p>}
    {(message || menu.error) && <p role="status">{message || menu.error}</p>}
    {canEdit && languages.data && restaurant.addons?.includes('languages') && <MenuLanguages languages={languages.data} categories={categories} onSaved={languages.setData}/>}
    {items.length > 0 && (paper
      ? <PaperMenu restaurant={restaurant} items={items} languages={languages.data} onClose={() => setPaper(false)}/>
      : <p><button type="button" className="secondary" onClick={() => setPaper(true)}>Print the menu</button></p>)}
    <div className={canEdit ? 'grid' : ''}>
      <div className="card">
        {!menu.data ? <p role="status">Loading menu…</p> : items.length ? items.map((item, index) => <div className="item" key={item.id} {...(canEdit && items.length > 1 ? {...source(item.id, item.name, String(item.id)), ...zone(String(item.id))} : {})}>
          {item.photo_url && <img className="owner-menu-photo" src={item.photo_url} alt=""/>}
          <div>
            <strong>{item.name}</strong>
            <p>{item.category || 'Uncategorized'} · {item.available ? 'Available' : <b className="soldout">Sold out</b>}</p>
            {item.description && <p>{item.description}</p>}
            {item.allergens && <p>Allergens: {item.allergens}</p>}
            {item.barcode && <p>Barcode: {item.barcode}</p>}
            {canEdit && languages.data?.extra.length > 0 && <p className="translated">
              {languages.data.extra.map(code => `${languages.data.names[code] || code} ${item.translations?.[code]?.name ? '✓' : '–'}`).join(' · ')}
            </p>}
            {canEdit && <div className="photo-actions">
              <label className="photo-replace">{item.photo_url ? 'Change photo' : 'Add photo'}
                <input type="file" accept="image/jpeg,image/png" onChange={e => { const file = e.target.files?.[0]; if (file) uploadPhoto(item.id, file); e.target.value = ''; }}/></label>
              {item.photo_url && <button className="text" disabled={busy} onClick={() => act(() => api(`/menu/${item.id}/photo`, {method: 'DELETE'}), 'Photo removed.')}>Remove photo</button>}
            </div>}
          </div>
          <span>{money(item.price, restaurant.currency)}</span>
          <div className="item-actions">
            <button className="text" disabled={busy} onClick={() => act(() => api(`/menu/${item.id}/availability`, send('PUT', {available: !item.available})))}>{item.available ? 'Mark sold out' : 'Mark available'}</button>
            {canEdit && <>
              <button className="text" aria-label={`Move ${item.name} up`} disabled={busy || index === 0} onClick={() => act(() => api(`/menu/${item.id}/move`, send('POST', {direction: 'up'})))}>↑</button>
              <button className="text" aria-label={`Move ${item.name} down`} disabled={busy || index === items.length - 1} onClick={() => act(() => api(`/menu/${item.id}/move`, send('POST', {direction: 'down'})))}>↓</button>
              <button className="text" onClick={() => setEditing(editing === item.id ? null : item.id)}>Edit</button>
              <button className="text danger" disabled={busy} onClick={async () => { if (await ask(`Remove ${item.name} from the menu?`, {action: 'Remove', danger: true})) act(() => api(`/menu/${item.id}`, {method: 'DELETE'}), 'Item removed.'); }}>Remove</button>
            </>}
          </div>
          {editing === item.id && <MenuEditor item={item} currency={restaurant.currency} languages={languages.data} busy={busy} onCancel={() => setEditing(null)}
            onSave={values => act(async () => { await api(`/menu/${item.id}`, send('PUT', values)); setEditing(null); }, 'Item saved.')}/>}
        </div>) : <p>{canEdit ? 'Add your first menu item.' : 'The menu is empty.'}</p>}
      </div>
      {canEdit && <details className="card menu-paste-card" open={!menu.data?.length}>
        <summary><h3>Add many dishes at once</h3></summary>
        <MenuPaste currency={restaurant.currency} onAdded={() => menu.reload()}/>
      </details>}
      {canEdit && <form className="card" onSubmit={add}>
        <h3>Add an item</h3>
        <label>Name<input name="name" required maxLength="120"/></label>
        <label>Category<input name="category" maxLength="100" placeholder="e.g. Main dishes" list="menu-categories"/></label>
        <datalist id="menu-categories">{categories.map(c => <option key={c} value={c}/>)}</datalist>
        <label>Description<textarea name="description" rows="4" maxLength="500"/></label>
        <label>Allergens<input name="allergens" maxLength="500" placeholder="e.g. milk, wheat"/></label>
        <label>Photo <span className="optional">(optional, JPEG or PNG, up to 5 MB)</span><input name="photo" type="file" accept="image/jpeg,image/png"/></label>
        <label>Price in {restaurant.currency}<input name="price" type="number" min="0" {...priceInput(restaurant.currency)} required/></label>
        <label>Barcode <span className="optional">(optional, for the self-checkout)</span><input name="barcode" maxLength="64" autoComplete="off"/></label>
        <button disabled={busy}>Add to menu</button>
      </form>}
    </div>
    {ghost}
  </section>;
}
