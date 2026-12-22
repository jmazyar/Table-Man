// Which TableMan download fits the visitor's computer. Used by the website's download buttons
// (any element with data-download) and by the online demo's bar. Nothing is sent anywhere: the
// browser's own description of the computer is read here, on the page.

const LATEST = 'https://github.com/jmazyar/Table-Man/releases/latest/download/';

export const programs = [
  {file: 'tableman-windows-x64.exe', os: 'windows', arch: 'x64', short: 'Windows', label: 'Windows (Intel or AMD processor)'},
  {file: 'tableman-windows-arm64.exe', os: 'windows', arch: 'arm64', short: 'Windows on ARM', label: 'Windows on ARM (such as Snapdragon laptops)'},
  {file: 'tableman-macos.zip', os: 'mac', arch: 'any', short: 'Mac', label: 'Mac (Apple silicon or Intel)'},
  {file: 'tableman-linux-x64', os: 'linux', arch: 'x64', short: 'Linux', label: 'Linux PC (Intel or AMD processor)'},
  {file: 'tableman-linux-arm64', os: 'linux', arch: 'arm64', short: 'Linux on ARM', label: 'Linux on ARM with a screen (such as a Raspberry Pi)'},
  {file: 'tableman-linux-x64-server', os: 'linux', arch: 'x64', server: true, short: 'Linux server', label: 'Linux server without a screen'},
  {file: 'tableman-linux-arm64-server', os: 'linux', arch: 'arm64', server: true, short: 'Linux ARM server', label: 'Linux ARM server without a screen'},
  {file: 'tableman-android.apk', os: 'android', arch: 'arm', short: 'Android', label: 'Android tablet or phone (Android 8 or newer)'},
];

export const url = program => LATEST + program.file;

/** The program for this computer or Android device, or null where TableMan does not run (iPhone, iPad). */
export async function detect() {
  const ua = navigator.userAgent;
  const touchMac = /Macintosh/.test(ua) && navigator.maxTouchPoints > 1; // an iPad asking for desktop pages
  let os = null;
  if (/Android/.test(ua)) return programs.find(p => p.os === 'android');
  if (/iPhone|iPad|iPod/.test(ua) || touchMac) os = null;
  else if (/Windows/.test(ua)) os = 'windows';
  else if (/Macintosh|Mac OS X/.test(ua)) os = 'mac';
  else if (/Linux|X11|CrOS/.test(ua)) os = 'linux';
  if (!os) return null;
  // One Mac program runs on every Mac.
  if (os === 'mac') return programs.find(p => p.os === 'mac');

  let arch = null;
  try {
    // Chrome and Edge say the processor when asked.
    const hints = await navigator.userAgentData?.getHighEntropyValues(['architecture']);
    if (hints?.architecture) arch = hints.architecture === 'arm' ? 'arm64' : 'x64';
  } catch { /* not offered */ }
  if (!arch) {
    arch = /aarch64|arm64|armv8/i.test(`${ua} ${navigator.platform}`) ? 'arm64' : 'x64';
  }
  return programs.find(p => p.os === os && p.arch === arch && !p.server) || null;
}

/** Fills in the website's download buttons. */
async function fill() {
  const buttons = document.querySelectorAll('[data-download]');
  if (!buttons.length) return;
  const program = await detect();
  buttons.forEach(button => {
    if (program) {
      button.href = url(program);
      button.textContent = `Download for ${program.short}`;
      button.title = program.file;
    } else {
      // An iPhone or iPad: the list on the install page says which file to get on the computer.
      button.href = button.dataset.download || 'install.html#download';
      button.textContent = 'Download for your computer';
    }
  });
}

if (typeof document !== 'undefined') fill();
