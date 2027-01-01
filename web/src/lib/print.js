/**
 * Prints only one part of the page: the body gets the class `printing-<part>` until printing ends,
 * and the print styles hide everything else (body.printing-menu, printing-day, printing-receipt).
 */
export function printOnly(part) {
  const name = `printing-${part}`;
  const done = () => { document.body.classList.remove(name); window.removeEventListener('afterprint', done); };
  document.body.classList.add(name);
  window.addEventListener('afterprint', done);
  window.print();
}
