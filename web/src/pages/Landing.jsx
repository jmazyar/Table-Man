import React from 'react';

export default function Landing({open, signedIn, onLogout}) {
  return <div className="landing">
    <div className="landing-copy">
      <p className="eyebrow">FOR RESTAURANTS</p>
      <h1>Make every table <em>feel welcome.</em></h1>
      <p className="lead">Bring your menu, table orders, reservations and your team together in one welcoming place.</p>
      <div className="landing-actions">
        {signedIn
          ? <><button onClick={() => open('dashboard')}>Open dashboard</button><button className="secondary" onClick={onLogout}>Sign out</button></>
          : <><button onClick={() => open('register')}>Create your restaurant</button><button className="secondary" onClick={() => open('login')}>Sign in</button></>}
      </div>
      <div className="steps">
        <div><strong>Your menu</strong><small>Share a link and table QR codes with your guests</small></div>
        <div><strong>Orders & bills</strong><small>Kitchen display, table bills and payments</small></div>
        <div><strong>Reservations</strong><small>Opening hours, live availability and reminders by email</small></div>
      </div>
    </div>
    <div className="landing-art">
      <div className="visual-caption">TableMan · FOR GOOD GATHERINGS</div>
      <div className="plate"><div className="plate-inner">A little more<br/><em>together.</em></div></div>
      <div className="visual-footer">Make room for<br/>good moments.</div>
    </div>
  </div>;
}
