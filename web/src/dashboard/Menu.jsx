import React, {useState} from 'react';
import {ask} from '../components/Ask';
import {api, send} from '../lib/api';
import {money} from '../lib/format';
import {useAction, useResource} from '../lib/hooks';
import MenuEditor from './MenuEditor';
import MenuLanguages from './MenuLanguages';

/** Menu management. Staff can only mark dishes available or sold out. */
export default function Menu({restaurant, canEdit}) {
  const menu = useResource('/menu');
  const languages = useResource('/menu/languages');
  const [editing, setEditing] = useState(null);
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
      allergens: fields.get('allergens'), price: Math.round(Number(fields.get('price')) * 100)};
    const body = new FormData();
    body.append('item', new Blob([JSON.stringify(item)], {type: 'application/json'}));
    if (photo?.size) body.append('photo', photo);
    act(async () => { await api('/menu', {method: 'POST', body}); form.reset(); }, 'Item added.');
  }

  const items = menu.data || [];
  const categories = [...new Set(items.map(item => item.category?.trim()).filter(Boolean))];
  return <section>
    <p className="eyebrow">YOUR OFFERING</p><h2>Menu</h2>
    {!canEdit && <p>Mark dishes as sold out or available again. A manager or the owner can change the menu.</p>}
    {(message || menu.error) && <p role="status">{message || menu.error}</p>}
    {canEdit && languages.data && <MenuLanguages languages={languages.data} categories={categories} onSaved={languages.setData}/>}
    <div className={canEdit ? 'grid' : ''}>
      <div className="card">
        {!menu.data ? <p role="status">Loading menu…</p> : items.length ? items.map((item, index) => <div className="item" key={item.id}>
          {item.photo_url && <img className="owner-menu-photo" src={item.photo_url} alt=""/>}
          <div>
            <strong>{item.name}</strong>
            <p>{item.category || 'Uncategorized'} · {item.available ? 'Available' : <b className="soldout">Sold out</b>}</p>
            {item.description && <p>{item.description}</p>}
            {item.allergens && <p>Allergens: {item.allergens}</p>}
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
      {canEdit && <form className="card" onSubmit={add}>
        <h3>Add an item</h3>
        <label>Name<input name="name" required maxLength="120"/></label>
        <label>Category<input name="category" maxLength="100" placeholder="e.g. Main dishes" list="menu-categories"/></label>
        <datalist id="menu-categories">{categories.map(c => <option key={c} value={c}/>)}</datalist>
        <label>Description<textarea name="description" rows="4" maxLength="500"/></label>
        <label>Allergens<input name="allergens" maxLength="500" placeholder="e.g. milk, wheat"/></label>
        <label>Photo <span className="optional">(optional, JPEG or PNG, up to 5 MB)</span><input name="photo" type="file" accept="image/jpeg,image/png"/></label>
        <label>Price in {restaurant.currency}<input name="price" type="number" min="0" max="100000" step="0.01" required/></label>
        <button disabled={busy}>Add to menu</button>
      </form>}
    </div>
  </section>;
}
