import React from 'react';

/** Edit form for one menu item. Prices are entered in major units and stored in hundredths. */
export default function MenuEditor({item, currency, onSave, onCancel, busy}) {
  function submit(event) {
    event.preventDefault();
    const values = Object.fromEntries(new FormData(event.currentTarget));
    values.price = Math.round(Number(values.price) * 100);
    values.available = values.available === 'on';
    onSave(values);
  }
  return <form className="menu-editor" onSubmit={submit}>
    <label>Name<input name="name" required maxLength="120" defaultValue={item.name}/></label>
    <label>Category<input name="category" maxLength="100" defaultValue={item.category || ''}/></label>
    <label>Description<textarea name="description" rows="4" maxLength="500" defaultValue={item.description}/></label>
    <label>Allergens<input name="allergens" maxLength="500" defaultValue={item.allergens || ''} placeholder="e.g. milk, wheat"/></label>
    <label>Price in {currency}<input name="price" type="number" min="0" max="100000" step="0.01" required defaultValue={(item.price / 100).toFixed(2)}/></label>
    <label className="delivery-toggle"><input type="checkbox" name="available" defaultChecked={item.available}/> Available to order</label>
    <div className="guest-actions"><button disabled={busy}>Save item</button><button type="button" className="secondary" onClick={onCancel}>Cancel</button></div>
  </form>;
}
