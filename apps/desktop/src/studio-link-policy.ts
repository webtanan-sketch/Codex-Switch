/** Only explicit HTTP(S) links may leave the app through the system browser. */
export function safeExternalUrl(value: string): string | null {
  if (value.length > 4096) return null;
  try {
    const url = new URL(value);
    if ((url.protocol !== "https:" && url.protocol !== "http:") ||
        !url.hostname || url.username || url.password) return null;
    return url.href;
  } catch {
    return null;
  }
}
