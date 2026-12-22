import {currencies, wholeUnits} from './format';

/**
 * Reads a menu written as plain text, one dish per line, such as a list pasted from a Word file
 * or a website:
 *
 *   Starters:
 *   Garlic bread 4.50
 *   Margherita 9.50 - tomato, mozzarella, basil
 *
 * A line with a price is a dish: its name, then the price (with or without a currency sign), then
 * optionally a description after " - ". A line without a price starts a category. Prices are
 * returned in hundredths, as the server stores them.
 */

// A price: an optional currency sign or code, digits with . , ' or space as separators, an optional
// sign or code after it.
const SIGN = String.raw`(?:[€$£¥₹₫฿₦₵]|R\$|Rp|RM|S\/|${currencies.join('|')})`;
const DISH = new RegExp(String.raw`^(.+?)[\s.…·:]*\s${SIGN}?\s*(\d[\d.,' ]*)\s*${SIGN}?\s*(?:[-–—|:]\s*(.*))?$`);
// Leading bullets and numbering ("- ", "• ", "1. ") are not part of a name.
const BULLET = /^\s*(?:[-*•·]|\d{1,3}[.)])\s+/;

/** A written price as hundredths: "9.50", "9,50", "1,250.00", "1.250,00", "150.000" (dong). */
export function readPrice(text, currency) {
  const t = text.replace(/[\s']/g, '');
  if (wholeUnits(currency)) {
    // Whole units only: every . and , separates thousands.
    const units = Number(t.replace(/[.,]/g, ''));
    return Number.isFinite(units) ? units * 100 : NaN;
  }
  let number = t;
  const dot = t.lastIndexOf('.'), comma = t.lastIndexOf(',');
  if (dot >= 0 && comma >= 0) {
    // Both: the last one is the decimal point.
    number = dot > comma ? t.replace(/,/g, '') : t.replace(/\./g, '').replace(',', '.');
  } else if (comma >= 0) {
    number = /,\d{1,2}$/.test(t) ? t.replace(/,(?=\d{1,2}$)/, '.').replace(/,/g, '') : t.replace(/,/g, '');
  } else if (dot >= 0 && !/\.\d{1,2}$/.test(t)) {
    number = t.replace(/\./g, '');
  }
  const value = Number(number);
  return Number.isFinite(value) ? Math.round(value * 100) : NaN;
}

/** The dishes in the text, each with its category, and any lines that could not be read. */
export function readMenu(text, currency) {
  const dishes = [], problems = [];
  let category = '';
  text.split(/\r?\n/).forEach((raw, index) => {
    const line = raw.replace(BULLET, '').trim();
    if (!line) return;
    const match = /\d/.test(line) && line.match(DISH);
    const price = match ? readPrice(match[2], currency) : NaN;
    if (!match || !Number.isFinite(price)) {
      // No price: a category heading, without a trailing colon or leading "#".
      const heading = line.replace(/^#+\s*/, '').replace(/:\s*$/, '').trim();
      if (heading.length > 100) problems.push(`Line ${index + 1}: no price found, and too long for a category.`);
      else category = heading;
      return;
    }
    const name = match[1].trim();
    const description = (match[3] || '').trim();
    if (name.length > 120) problems.push(`Line ${index + 1}: the name is longer than 120 characters.`);
    else if (description.length > 500) problems.push(`Line ${index + 1}: the description is longer than 500 characters.`);
    else if (price <= 0) problems.push(`Line ${index + 1}: the price is 0.`);
    else dishes.push({name, price, description, category});
  });
  return {dishes, problems};
}
