const TOKEN_KEY = 'tablelane_token';

// The online demo answers API requests in the browser instead of calling a server.
const demo = import.meta.env.VITE_DEMO ? import('./demo.js') : null;
const request = async (url, init) => demo ? (await demo).demoFetch(url, init) : fetch(url, init);

export const session = {
  token: () => localStorage.getItem(TOKEN_KEY),
  set: token => localStorage.setItem(TOKEN_KEY, token),
  clear: () => localStorage.removeItem(TOKEN_KEY),
  key: TOKEN_KEY,
};

/** Calls the API. Throws an Error with the server's message; a 401 on a signed-in request ends the session. */
export async function api(path, options = {}) {
  const token = session.token();
  const isForm = options.body instanceof FormData;
  const response = await request(`/api${path}`, {
    ...options,
    headers: {
      ...(isForm || !options.body ? {} : {'Content-Type': 'application/json'}),
      ...(token ? {Authorization: `Bearer ${token}`} : {}),
      ...options.headers,
    },
  });
  if (response.status === 401 && token && !path.startsWith('/public/')) {
    window.dispatchEvent(new CustomEvent('tableman:unauthorized'));
  }
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    const error = Error(data.detail || (response.status >= 500 ? 'The server is unavailable. Please try again.' : 'Please check the form'));
    error.status = response.status; // absent when the request never reached the server
    throw error;
  }
  return data;
}

export const send = (method, data) => ({method, body: JSON.stringify(data)});

/** Downloads an authenticated file, such as the CSV export. */
export async function download(path, filename) {
  const token = session.token();
  const response = await request(`/api${path}`, {headers: token ? {Authorization: `Bearer ${token}`} : {}});
  if (!response.ok) {
    const data = await response.json().catch(() => ({}));
    throw Error(data.detail || 'Download failed');
  }
  const blob = await response.blob();
  // In the TableMan Android app's screen mode there is no browser to save files: the app does.
  if (window.TableManScreen) {
    const data = await new Promise(done => { const reader = new FileReader(); reader.onload = () => done(reader.result); reader.readAsDataURL(blob); });
    window.TableManScreen.save(filename, blob.type || 'application/octet-stream', String(data).split(',')[1] || '');
    return;
  }
  const url = URL.createObjectURL(blob);
  const link = Object.assign(document.createElement('a'), {href: url, download: filename});
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
