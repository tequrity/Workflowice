// The kind of device the app runs on.

/** The app runs on Android (WebView adds "Android" to the User-Agent). */
export const isAndroid = (ua: string = typeof navigator === "undefined" ? "" : navigator.userAgent): boolean =>
  /\bAndroid\b/i.test(ua);
