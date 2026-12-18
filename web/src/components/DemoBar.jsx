import React from 'react';
import {base} from '../lib/format';

/** Shown only in the online demo build: what the demo is, and a way to start over. */
export default function DemoBar() {
  async function reset() {
    const {resetDemo} = await import('../lib/demo.js');
    resetDemo();
    location.href = base;
  }
  return <div className="demo-bar" role="note">
    <span><strong>Online demo.</strong> Sample data, kept only in this browser.</span>
    <a href={`${base}?restaurant=demo-bistro`}>Guest page</a>
    <a href={`${base}?owner=1`}>Dashboard</a>
    <a href={`${base}../install.html`}>Install TableMan</a>
    <button type="button" className="text" onClick={reset}>Reset demo</button>
  </div>;
}
