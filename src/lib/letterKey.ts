/**
 * The Latin letter of a pressed key, whatever the keyboard layout: with a Ukrainian or another non-Latin layout `key` is
 * the letter of that layout ("м" on the V key), so Ctrl+V would not be recognized. A Latin layout keeps its own letters
 * (Dvorak, AZERTY), because there `key` is what is printed on the key.
 */
export function letterKey(e: { key: string; code?: string }): string {
  const key = e.key.toLowerCase();
  if (/^[a-z]$/.test(key)) return key;
  return /^Key([A-Z])$/.exec(e.code ?? "")?.[1].toLowerCase() ?? key;
}
