/** Sound and browser notifications for new orders and table requests in the dashboard. */
const KEY = 'tableman_alerts';
let audio;

export const alertsEnabled = () => localStorage.getItem(KEY) === 'on';

export async function setAlertsEnabled(on) {
  localStorage.setItem(KEY, on ? 'on' : 'off');
  if (on) {
    chime();
    if ('Notification' in window && Notification.permission === 'default') await Notification.requestPermission().catch(() => {});
  }
}

export function chime() {
  try {
    audio = audio || new (window.AudioContext || window.webkitAudioContext)();
    const now = audio.currentTime;
    [660, 880].forEach((frequency, index) => {
      const oscillator = audio.createOscillator();
      const gain = audio.createGain();
      oscillator.frequency.value = frequency;
      gain.gain.setValueAtTime(0.0001, now + index * 0.18);
      gain.gain.exponentialRampToValueAtTime(0.25, now + index * 0.18 + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + index * 0.18 + 0.3);
      oscillator.connect(gain).connect(audio.destination);
      oscillator.start(now + index * 0.18);
      oscillator.stop(now + index * 0.18 + 0.32);
    });
  } catch { /* audio is optional */ }
}

export function notify(title, body) {
  if (!alertsEnabled()) return;
  chime();
  if ('Notification' in window && Notification.permission === 'granted' && document.visibilityState === 'hidden') {
    try { new Notification(title, {body, tag: 'tableman'}); } catch { /* not supported on this device */ }
  }
}
