import React, {useEffect, useRef} from 'react';
import QRCode from 'qrcode';
import {restaurantUrl} from '../lib/format';

/** Opens a print window with one or more labelled QR images. */
export function printCodes(title, codes) {
  const w = window.open('', '_blank');
  if (!w) return;
  w.document.title = title;
  const style = w.document.createElement('style');
  style.textContent = 'body{font-family:sans-serif;display:flex;flex-wrap:wrap;gap:24px;justify-content:center}figure{margin:0;padding:18px;border:1px dashed #999;text-align:center;break-inside:avoid}figcaption{font-size:20px;font-weight:700;margin-bottom:8px}img{width:220px;height:220px}';
  w.document.head.append(style);
  let pending = codes.length;
  codes.forEach(code => {
    const figure = w.document.createElement('figure');
    const caption = w.document.createElement('figcaption');
    caption.textContent = code.label;
    const img = w.document.createElement('img');
    img.alt = code.label;
    img.onload = () => { pending -= 1; if (pending === 0) w.print(); };
    img.src = code.image;
    figure.append(caption, img);
    w.document.body.append(figure);
  });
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
