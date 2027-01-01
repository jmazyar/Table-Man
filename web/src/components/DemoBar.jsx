import React, {useEffect, useState} from 'react';
import {base} from '../lib/format';

/** Shown only in the online demo build: what the demo is, and a way to start over. */
export default function DemoBar() {
  // The website's download script (download.js, one folder up) says which program fits this computer.
  const [program, setProgram] = useState(null);
  useEffect(() => {
    import(/* @vite-ignore */ new URL(`${base}../download.js`, location.href).href)
      .then(async ({detect, url}) => { const found = await detect(); if (found) setProgram({...found, href: url(found)}); })
      .catch(() => {});
  }, []);
  async function reset() {
    const {resetDemo} = await import('../lib/demo/index.js');
    resetDemo();
    location.href = base;
  }
  return <div className="demo-bar" role="note">
    <span><strong>Online demo.</strong> Sample data, kept only in this browser.</span>
    <a href={`${base}?restaurant=demo-bistro`}>Guest page</a>
    <a href={`${base}?owner=1`}>Dashboard</a>
    <a href={`${base}?kiosk=1`}>Kiosk</a>
    <a href={`${base}?kiosk=scan`}>Self-checkout</a>
    {program && <a href={program.href} title={program.file}>Download for {program.short}</a>}
    <a href={`${base}../install.html`}>{program ? 'Other systems' : 'Install TableMan'}</a>
    <button type="button" className="text" onClick={reset}>Reset demo</button>
  </div>;
}
