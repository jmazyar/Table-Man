import React, {useEffect, useRef} from 'react';
import QRCode from 'qrcode';
import {restaurantUrl} from '../lib/format';

// The brand kit's logo and colour on printed cards, set by the dashboard (Dashboard.jsx).
let printBrand = {};
export const setPrintBrand = brand => { printBrand = brand || {}; };

/** Prints the codes from this page (no pop-up window, so it also works inside the TableMan app). */
export function printCodes(title, codes) {
  document.getElementById('print-area')?.remove();
  const area = document.createElement('div');
  area.id = 'print-area';
  const heading = document.createElement('h1');
  heading.textContent = title;
  area.append(heading);
  const {logo, color} = printBrand;
  let pending = codes.length * (logo ? 2 : 1);
  const ready = () => {
    const cleanup = () => { area.remove(); document.title = previousTitle; window.removeEventListener('afterprint', cleanup); };
    window.addEventListener('afterprint', cleanup);
    window.print();
  };
  const previousTitle = document.title;
  document.title = title;
  codes.forEach(code => {
    const figure = document.createElement('figure');
    const caption = document.createElement('figcaption');
    caption.textContent = code.label;
    if (color) { figure.style.border = `3px solid ${color}`; caption.style.color = color; }
    if (logo) {
      const mark = document.createElement('img');
      mark.className = 'print-logo';
      mark.alt = '';
      mark.onload = mark.onerror = () => { pending -= 1; if (pending === 0) ready(); };
      mark.src = logo;
      figure.append(mark);
    }
    const img = document.createElement('img');
    img.alt = code.label;
    img.onload = img.onerror = () => { pending -= 1; if (pending === 0) ready(); };
    img.src = code.image;
    figure.append(caption, img);
    area.append(figure);
  });
  document.body.append(area);
}

export async function tableCodeImage(slug, table) {
  return QRCode.toDataURL(restaurantUrl(slug, table), {width: 440, margin: 2});
}

export default function QRCard({slug, table, name}) {
  const canvas = useRef(null);
  useEffect(() => { QRCode.toCanvas(canvas.current, restaurantUrl(slug, table), {width: 180, margin: 2}); }, [slug, table]);
  return <div className="card qr">
    <strong>Table {table}</strong>
    <canvas ref={canvas}/>
    <button className="secondary" onClick={() => printCodes(`Table ${table}`, [{label: `${name} · Table ${table}`, image: canvas.current.toDataURL()}])}>Print QR</button>
  </div>;
}
