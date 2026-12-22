import React, {useMemo, useState} from 'react';
import {api, send} from '../lib/api';
import {money} from '../lib/format';
import {useAction} from '../lib/hooks';
import {readMenu} from '../lib/menuText';

const EXAMPLE = `Starters:
Garlic bread 4.50
Soup of the day 6
Mains:
Margherita 9.50 - tomato, mozzarella, basil
Drinks:
Lemonade 3.20`;

/** A whole menu typed or pasted as text, one dish per line, checked as it is typed and added at once. */
export default function MenuPaste({currency, onAdded, intro = true}) {
  const [text, setText] = useState('');
  const action = useAction();
  const {dishes, problems} = useMemo(() => readMenu(text, currency), [text, currency]);
  const categories = [...new Set(dishes.map(dish => dish.category))];

  function add() {
    action.run(async () => {
      const menu = await api('/menu/many', send('POST', {items: dishes}));
      setText('');
      await onAdded?.(menu);
    }, `${dishes.length} ${dishes.length === 1 ? 'dish' : 'dishes'} added.`);
  }

  return <div className="menu-paste">
    {intro && <p>One dish per line: its name, its price, and a description after a dash if you like. A line without a price starts a category.
      You can paste a menu from a Word file or a website and correct it here. Photos and allergens can be added later.</p>}
    <label>Your menu
      <textarea value={text} onChange={e => setText(e.target.value)} rows={10} placeholder={EXAMPLE} spellCheck={false}/></label>
    {problems.length > 0 && <ul className="menu-paste-problems" role="alert">{problems.map(p => <li key={p}>{p}</li>)}</ul>}
    {dishes.length > 0 && <div className="menu-paste-preview" aria-live="polite">
      <p><strong>{dishes.length} {dishes.length === 1 ? 'dish' : 'dishes'}</strong>{categories.some(Boolean) && ` in ${categories.filter(Boolean).length} ${categories.filter(Boolean).length === 1 ? 'category' : 'categories'}`}:</p>
      {categories.map(category => <div key={category}>
        {category && <h4>{category}</h4>}
        <ul>{dishes.filter(dish => dish.category === category).map((dish, i) => <li key={i}>
          <span>{dish.name}{dish.description && <small> · {dish.description}</small>}</span><strong>{money(dish.price, currency)}</strong>
        </li>)}</ul>
      </div>)}
    </div>}
    <button type="button" disabled={!dishes.length || problems.length > 0 || action.busy} onClick={add}>
      {dishes.length ? `Add ${dishes.length} ${dishes.length === 1 ? 'dish' : 'dishes'}` : 'Add dishes'}</button>
    {action.message && <p role="status">{action.message}</p>}
  </div>;
}
