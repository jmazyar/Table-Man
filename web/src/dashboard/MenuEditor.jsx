import React from 'react';
import {priceInput, wholeUnits} from '../lib/format';

/** Edit form for one menu item, with its translations. Prices are entered in major units and
 * stored in hundredths. */
export default function MenuEditor({item, currency, languages, onSave, onCancel, busy}) {
  const extra = languages?.extra || [];
  function submit(event) {
    event.preventDefault();
    const values = {};
    const translations = {};
    for (const [key, value] of new FormData(event.currentTarget)) {
      const [, code, field] = key.match(/^tr\.([^.]+)\.(\w+)$/) || [];
      if (code) translations[code] = {...translations[code], [field]: value};
      else values[key] = value;
    }
    values.price = Math.round(Number(values.price) * 100);
    values.available = values.available === 'on';
    if (extra.length) values.translations = {...item.translations, ...translations};
    onSave(values);
  }
  return <form className="menu-editor" onSubmit={submit}>
    <label>Name<input name="name" required maxLength="120" defaultValue={item.name}/></label>
    <label>Category<input name="category" maxLength="100" defaultValue={item.category || ''}/></label>
    <label>Description<textarea name="description" rows="4" maxLength="500" defaultValue={item.description}/></label>
    <label>Allergens<input name="allergens" maxLength="500" defaultValue={item.allergens || ''} placeholder="e.g. milk, wheat"/></label>
    <label>Price in {currency}<input name="price" type="number" min="0" {...priceInput(currency)} required defaultValue={(item.price / 100).toFixed(wholeUnits(currency) ? 0 : 2)}/></label>
    <label>Barcode <span className="optional">(optional, for the self-checkout: scan it here or type it)</span>
      <input name="barcode" maxLength="64" autoComplete="off" defaultValue={item.barcode || ''}/></label>
    <label className="delivery-toggle"><input type="checkbox" name="available" defaultChecked={item.available}/> Available to order</label>
    {extra.map(code => <details key={code} className="translation" lang={code} open={!item.translations?.[code]?.name}>
      <summary>{languages.names[code] || code}</summary>
      <label>Name<input name={`tr.${code}.name`} maxLength="120" defaultValue={item.translations?.[code]?.name || ''} placeholder={item.name}/></label>
      <label>Description<textarea name={`tr.${code}.description`} rows="3" maxLength="500" defaultValue={item.translations?.[code]?.description || ''}/></label>
      <label>Allergens<input name={`tr.${code}.allergens`} maxLength="500" defaultValue={item.translations?.[code]?.allergens || ''}/></label>
    </details>)}
    <div className="guest-actions"><button disabled={busy}>Save item</button><button type="button" className="secondary" onClick={onCancel}>Cancel</button></div>
  </form>;
}
