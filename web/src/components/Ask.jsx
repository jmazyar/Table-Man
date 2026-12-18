import React, {useEffect, useRef, useState} from 'react';
import {createRoot} from 'react-dom/client';

/**
 * Asks a question in the page instead of the browser's confirm() and prompt(), which are small
 * on tablets and not available in every app window. Resolves to true or false, or, with `input`,
 * to the typed text or null.
 */
export function ask(message, {action = 'OK', danger = false, input = null} = {}) {
  return new Promise(resolve => {
    const host = document.createElement('div');
    document.body.append(host);
    const root = createRoot(host);
    const done = value => { root.unmount(); host.remove(); resolve(value); };
    root.render(<Ask message={message} action={action} danger={danger} input={input} done={done}/>);
  });
}

function Ask({message, action, danger, input, done}) {
  const dialog = useRef(null);
  const [value, setValue] = useState('');
  const cancel = () => done(input ? null : false);
  useEffect(() => { dialog.current.showModal(); }, []);
  return <dialog ref={dialog} className="ask" onCancel={event => { event.preventDefault(); cancel(); }}>
    <form onSubmit={event => { event.preventDefault(); done(input ? value : true); }}>
      <p>{message}</p>
      {input && <input type={input.type || 'text'} aria-label={input.label} minLength={input.minLength} maxLength={input.maxLength}
        autoComplete="off" required autoFocus value={value} onChange={event => setValue(event.target.value)}/>}
      <div className="ask-buttons">
        <button type="button" className="secondary" onClick={cancel}>Cancel</button>
        <button className={danger ? 'delete-button' : undefined} autoFocus={!input}>{action}</button>
      </div>
    </form>
  </dialog>;
}
