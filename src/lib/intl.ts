// Shared date formatters. `new Intl.DateTimeFormat` and `toLocaleDateString(…, options)` build an ICU formatter every
// time, which is the most expensive part of Intl and is needed hundreds of times per page view (stats charts, calendar,
// labels). Here there is one formatter per language and option set.
const dates = new Map<string, Intl.DateTimeFormat>();

/** Date formatter for a language and options, from the cache. */
export function dateFormat(locale: string, opts: Intl.DateTimeFormatOptions = {}): Intl.DateTimeFormat {
  const key = `${locale}|${JSON.stringify(opts)}`;
  let f = dates.get(key);
  if (!f) {
    f = new Intl.DateTimeFormat(locale, opts);
    dates.set(key, f);
  }
  return f;
}
