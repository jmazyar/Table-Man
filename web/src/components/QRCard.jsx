import React, {useEffect, useRef} from 'react';
import QRCode from 'qrcode';
import {restaurantUrl} from '../lib/format';

/** Opens a print window with one or more labelled QR images. */
/** Prints the codes from this page (no pop-up window, so it also works inside the TableMan app). */
export function printCodes(title, codes) {
  document.getElementById('print-area')?.remove();
  const area = document.createElement('div');
  area.id = 'print-area';
  const heading = document.createElement('h1');
  heading.textContent = title;
  area.append(heading);
  let pending = codes.length;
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
