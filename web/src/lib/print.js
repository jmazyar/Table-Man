/**
 * Prints only one part of the page: the body gets the class `printing-<part>` until printing ends,
 * and the print styles hide everything else (body.printing-menu, printing-day, printing-receipt).
 */
export function printOnly(part) {
  const name = `printing-${part}`;
  const done = () => { document.body.classList.remove(name); window.removeEventListener('afterprint', done); };
  // The Android screen app prints without an afterprint event, so an earlier part may still be marked.
  [...document.body.classList].filter(other => other.startsWith('printing-')).forEach(other => document.body.classList.remove(other));
  document.body.classList.add(name);
  window.addEventListener('afterprint', done);
  window.print();
}
