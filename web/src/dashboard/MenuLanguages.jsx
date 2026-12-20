import React, {useEffect, useState} from 'react';
import {api, send} from '../lib/api';
import {useAction} from '../lib/hooks';

/**
 * The menu's own language, the languages guests can switch to on the guest page, and the
 * category names in them. Each dish is translated in its own editor.
 */
export default function MenuLanguages({languages, categories, onSaved}) {
  const [base, setBase] = useState(languages.base);
  const [extra, setExtra] = useState(languages.extra);
  const [names, setNames] = useState(languages.categories || {});
  const {busy, message, run} = useAction();
  useEffect(() => { setBase(languages.base); setExtra(languages.extra); setNames(languages.categories || {}); }, [languages]);

  const label = code => languages.known.find(l => l.code === code)?.name || code;
  const toggle = code => setExtra(list => list.includes(code) ? list.filter(c => c !== code) : [...list, code]);
  const rename = (code, category, value) => setNames(all => ({...all, [code]: {...(all[code] || {}), [category]: value}}));
  const save = event => {
    event.preventDefault();
    run(async () => onSaved(await api('/menu/languages', send('PUT', {base, extra: extra.filter(c => c !== base), categories: names}))), 'Languages saved.');
  };

  return <details className="card menu-languages" open={languages.extra.length === 0 ? undefined : true}>
    <summary><strong>Menu in other languages</strong>{languages.extra.length > 0 && <span> · {languages.extra.map(label).join(', ')}</span>}</summary>
    <form onSubmit={save}>
      <p>Guests choose a language at the top of the menu, and their phone's language is chosen for them. Dishes and categories you have not translated show in the menu's own language. The kitchen always sees the menu's own language.</p>
      <label>Your menu is written in
        <select value={base} onChange={e => { setBase(e.target.value); setExtra(list => list.filter(c => c !== e.target.value)); }}>
          {languages.known.map(l => <option key={l.code} value={l.code}>{l.name}</option>)}
        </select>
      </label>
      <fieldset className="language-choices">
        <legend>Guests can also read it in <span className="optional">(up to 8)</span></legend>
        {languages.known.filter(l => l.code !== base).map(l => <label key={l.code} className="delivery-toggle" lang={l.code}>
          <input type="checkbox" checked={extra.includes(l.code)} disabled={!extra.includes(l.code) && extra.length >= 8} onChange={() => toggle(l.code)}/> {l.name}
        </label>)}
      </fieldset>
      {extra.length > 0 && categories.length > 0 && <fieldset>
        <legend>Category names</legend>
        <table className="table category-names">
          <thead><tr><th>{label(base)}</th>{extra.map(code => <th key={code} lang={code}>{label(code)}</th>)}</tr></thead>
          <tbody>{categories.map(category => <tr key={category}>
            <td>{category}</td>
            {extra.map(code => <td key={code}><input lang={code} aria-label={`${category} in ${label(code)}`} maxLength="100"
              value={names[code]?.[category] || ''} onChange={e => rename(code, category, e.target.value)}/></td>)}
          </tr>)}</tbody>
        </table>
      </fieldset>}
      {message && <p role="status">{message}</p>}
      <button disabled={busy}>Save languages</button>
    </form>
  </details>;
}
