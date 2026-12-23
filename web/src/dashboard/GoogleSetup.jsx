import React, {useState} from 'react';
import {money} from '../lib/format';
import QRCode from 'qrcode';
import {printCodes} from '../components/QRCard';
import {useResource} from '../lib/hooks';

const GOOGLE_LINKS_HELP = 'https://support.google.com/business/answer/6218037';
const GUIDE = 'https://jmazyar.github.io/Table-Man/online.html';

function Copy({label, value, onMessage}) {
  return <div className="card share-link">
    <input aria-label={label} readOnly value={value} onFocus={e => e.target.select()}/>
    <button className="secondary" onClick={() => navigator.clipboard?.writeText(value).then(() => onMessage(`${label} copied.`)).catch(() => onMessage('Select the text to copy it.'))}>Copy</button>
  </div>;
}

const Step = ({done, title, children}) => <li className={done ? 'done' : ''}>
  <h3>{done ? '✓ ' : ''}{title}</h3>{children}
</li>;

/** Menu as plain text, for typing or pasting into Google's menu editor. */
function menuText(items, currency) {
  const sections = new Map();
  for (const item of items.filter(i => i.available)) {
    const name = item.category || 'Menu';
    sections.set(name, [...(sections.get(name) || []), item]);
  }
  return [...sections].map(([name, list]) => [name.toUpperCase(),
    ...list.map(i => `${i.name} - ${money(i.price, currency)}${i.description ? `\n  ${i.description}` : ''}`)].join('\n')).join('\n\n');
}

/** Connecting the restaurant's Google Business Profile: links to menu, bookings and ordering, and reviews. */
export default function GoogleSetup({me}) {
  const network = useResource('/network', {poll: 15000});
  const menu = useResource('/menu');
  const [message, setMessage] = useState('');
  // Google needs an address that works from anywhere: the tunnel's, or an https address in use.
  const base = [network.data?.online_address, network.data?.address, location.origin].find(url => url?.startsWith('https://'));
  const quick = base?.endsWith('.trycloudflare.com');
  const page = base && `${base}/r/${me.slug}`;
  const details = [['address', 'Address'], ['phone', 'Phone'], ['cuisine', 'Kind of food']].filter(([key]) => !me[key]).map(([, label]) => label);

  return <section>
    <p className="eyebrow">GUESTS FIND YOU</p><h2>Google</h2>
    <p>Guests often find a restaurant on Google Search and Maps first. Add your TableMan links to your free <a href="https://www.google.com/business/" target="_blank" rel="noreferrer">Google Business Profile</a>, so the <strong>Menu</strong>, <strong>Reserve a table</strong> and <strong>Order online</strong> buttons there open your own pages: no commission, and the orders and bookings arrive here.</p>
    {message && <p role="status">{message}</p>}
    <ol className="google-steps">
      <Step done={Boolean(base) && !quick} title="A public address">
        {!network.data ? <p role="status">Checking…</p>
          : !base ? <p>Your guest page is only reachable on your Wi-Fi. Give TableMan an address that works from anywhere: your own address through the TableMan window (<strong>Own address…</strong>), as the <a href={GUIDE} target="_blank" rel="noreferrer">Going online guide</a> explains.</p>
          : quick ? <p>TableMan is online at <strong>{base}</strong>, but this free quick link changes every time TableMan starts, so Google would soon show a broken link. For Google, use your own address (<strong>Own address…</strong> in the TableMan window; see the <a href={GUIDE} target="_blank" rel="noreferrer">Going online guide</a>).</p>
          : <p>Your guest page: <a href={page} target="_blank" rel="noreferrer">{page}</a></p>}
      </Step>
      <Step done={details.length === 0} title="Your details">
        <p>{details.length ? <>Add {details.join(', ').toLowerCase()} under <a href="#settings">Settings → Details for Google</a>. </> : 'Address, phone and kind of food are filled in. '}
          TableMan puts them, with your menu, prices and opening hours, into your guest page in the format Google reads (schema.org).</p>
      </Step>
      <Step done={false} title="Add your links to Google">
        <ol>
          <li>Open your Business Profile: search Google for your restaurant's name while signed in with the Google account that manages it, or go to <a href="https://business.google.com" target="_blank" rel="noreferrer">business.google.com</a>. No profile yet? Create one there; Google confirms it's yours, often by post or phone.</li>
          <li>Choose <strong>Edit profile</strong>. On Google Search you can also choose <strong>Bookings</strong> or <strong>Food ordering</strong> directly.</li>
          <li>For the menu, bookings and food ordering, choose <strong>Add link</strong> and paste the matching link below. With several links, mark yours as preferred. (<a href={GOOGLE_LINKS_HELP} target="_blank" rel="noreferrer">Google's help</a>; names vary a little by country.)</li>
        </ol>
        {page ? <>
          <Copy label="Menu link" value={page} onMessage={setMessage}/>
          {me.reservations_enabled && <Copy label="Booking link" value={`${page}#book`} onMessage={setMessage}/>}
          {me.ordering_enabled && <Copy label="Ordering link" value={page} onMessage={setMessage}/>}
        </> : <p>The links appear here once TableMan has a public address.</p>}
      </Step>
      <Step done={false} title="Your menu on Google">
        <p>Google can show your dishes and prices in the profile's <strong>Menu</strong> tab. Enter them in Google's menu editor (<strong>Edit profile → Menu</strong>); this text of your current menu makes it quicker. Google also reads the menu from your guest page by itself, which can take a few weeks.</p>
        {menu.data && <button className="secondary" onClick={() => navigator.clipboard?.writeText(menuText(menu.data, me.currency)).then(() => setMessage('Menu copied as text.')).catch(() => setMessage('Copying is not allowed in this browser.'))}>Copy menu as text</button>}
      </Step>
      <Step done={Boolean(me.google_review_url)} title="Reviews">
        <p>{me.google_review_url ? 'Your review link is set: ' : ''}Guests see <strong>Review us on Google</strong> on your guest page, are asked for a review once they have paid, and get a review code on their receipt and on the checkout screen. {!me.google_review_url && <>In your Business Profile choose <strong>Ask for reviews</strong> (or <strong>Get more reviews</strong>), copy the link and paste it under <a href="#settings">Settings → Details for Google</a>.</>}</p>
        {me.google_review_url && <button className="secondary" onClick={async () => printCodes(`${me.name} · Review us on Google`, [{label: 'Enjoyed your meal? Scan to review us on Google', image: await QRCode.toDataURL(me.google_review_url, {width: 440, margin: 2})}])}>Print a review card</button>}
      </Step>
      <Step done={Boolean(me.google_verification)} title="Google Search Console">
        <p>The free <a href="https://search.google.com/search-console" target="_blank" rel="noreferrer">Search Console</a> shows how guests find your page on Google and lets you ask Google to read it again after a change.</p>
        <ol>
          <li>Add a property of the type <strong>URL prefix</strong> with your guest page{page ? <>: <strong>{page}</strong></> : ''}.</li>
          <li>Choose the <strong>HTML tag</strong> check, copy the tag and paste it under <a href="#settings">Settings → Details for Google</a>, save, then press <strong>Verify</strong> in Search Console.</li>
          <li>Under <strong>Sitemaps</strong>, submit {base ? <strong>{base}/sitemap.xml</strong> : 'sitemap.xml'}; it lists your guest page.</li>
        </ol>
      </Step>
      {page && !quick && <Step done={false} title="Check it">
        <p>Google's <a href={`https://search.google.com/test/rich-results?url=${encodeURIComponent(page)}`} target="_blank" rel="noreferrer">Rich Results Test</a> shows what Google reads from your guest page.</p>
      </Step>}
    </ol>
  </section>;
}
