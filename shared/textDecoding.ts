export interface DecodeTextOptions {
  /** The bytes are only the beginning of a file, so the last character may be cut in half. */
  partial?: boolean
  /** Trust `<meta charset>` when the bytes are not UTF-8. */
  html?: boolean
}

/**
 * Legacy 8-bit files: Cyrillic text (windows-1251) is mostly high bytes, Western text (windows-1252)
 * only has a few accented letters among ASCII ones.
 */
function looksLikeCyrillicLegacy(bytes: Uint8Array): boolean {
  let high = 0
  let ascii = 0
  for (const byte of bytes) {
    if (byte >= 0x80) high++
    else if ((byte >= 0x41 && byte <= 0x5a) || (byte >= 0x61 && byte <= 0x7a)) ascii++
  }
  return high + ascii > 0 && high / (high + ascii) >= 0.3
}

export function hasUtf16Bom(bytes: Uint8Array): boolean {
  return bytes.length >= 2
    && ((bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff))
}

function declaredHtmlCharset(bytes: Uint8Array): string | null {
  const head = new TextDecoder('windows-1252').decode(bytes.subarray(0, 2048))
  return /<meta[^>]*charset\s*=\s*["']?\s*([\w-]+)/i.exec(head)?.[1] ?? null
}

/** UTF-8 (with or without BOM), UTF-16 with BOM, otherwise the declared HTML charset or windows-1251/1252. */
export function decodeTextBytes(bytes: Uint8Array, options: DecodeTextOptions = {}): string {
  // In stream mode a character cut at the end is left out instead of failing the whole decode.
  const stream = {stream: options.partial === true}
  if (hasUtf16Bom(bytes)) {
    return new TextDecoder(bytes[0] === 0xff ? 'utf-16le' : 'utf-16be').decode(bytes, stream)
  }
  try {
    return new TextDecoder('utf-8', {fatal: true}).decode(bytes, stream)
  } catch {
    // Not UTF-8: fall through to the legacy code pages.
  }
  const declared = options.html ? declaredHtmlCharset(bytes) : null
  if (declared && !/^utf-?(8|16)/i.test(declared)) {
    try {
      return new TextDecoder(declared).decode(bytes, stream)
    } catch {
      // Unknown charset name: guess below.
    }
  }
  return new TextDecoder(looksLikeCyrillicLegacy(bytes) ? 'windows-1251' : 'windows-1252').decode(bytes)
}
