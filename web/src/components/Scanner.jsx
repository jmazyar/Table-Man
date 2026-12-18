import React, {useEffect, useState} from 'react';
import {Html5Qrcode} from 'html5-qrcode';
import {restaurantUrl, slugFromPath} from '../lib/format';

/** Camera scanner that accepts only table codes for the current restaurant. */
export default function Scanner({slug, onClose}) {
  const [message, setMessage] = useState('');
  useEffect(() => {
    const scanner = new Html5Qrcode('reader');
    let closed = false, stopping = false;
    async function stop() { if (scanner.isScanning && !stopping) { stopping = true; await scanner.stop(); } }
    scanner.start({facingMode: 'environment'}, {fps: 10, qrbox: {width: 220, height: 220}}, async value => {
      try {
        const url = new URL(value);
        const scanned = slugFromPath(url.pathname) || url.searchParams.get('restaurant');
        const table = Number(url.searchParams.get('table'));
        if (url.origin !== location.origin || scanned !== slug || !Number.isInteger(table) || table < 1) throw Error();
        await stop();
        location.href = restaurantUrl(slug, table);
      } catch { setMessage('Please scan a table code for this restaurant.'); }
    }, () => {}).then(() => { if (closed) stop(); })
      .catch(() => { if (!closed) setMessage('Camera unavailable. Use your phone camera to scan the table code.'); });
    return () => { closed = true; stop().catch(() => {}); };
  }, [slug]);
  useEffect(() => {
    const onKey = event => { if (event.key === 'Escape') onClose(); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);
  return <div className="modal-backdrop" onClick={event => { if (event.target === event.currentTarget) onClose(); }}>
    <div role="dialog" aria-modal="true" aria-labelledby="scanner-title" className="scanner-panel">
      <div className="scanner-heading"><h2 id="scanner-title">Scan your QR code</h2><button className="icon-button" onClick={onClose} aria-label="Close scanner">×</button></div>
      <p>Point your camera at your table code.</p>
      <div id="reader"/>
      <p role="status">{message}</p>
    </div>
  </div>;
}
