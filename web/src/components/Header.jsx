import React from 'react';
import {base} from '../lib/format';

export default function Header({signedIn, inManagement, onLogout}) {
  return <header>
    <a href={base} className="brand"><span className="brand-mark" aria-hidden="true"><i/><i/><i/></span>TableMan</a>
    <div className="header-actions">
      {signedIn ? <>
        {!inManagement && <a className="header-link" href={`${base}?owner=1`}>Restaurant dashboard</a>}
        <button type="button" className="header-signout" onClick={onLogout}>Sign out</button>
      </> : <a className="header-link" href={`${base}?owner=1`}>Restaurant sign in</a>}
    </div>
  </header>;
}
