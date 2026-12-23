// Keys of a browser as virtual keys of Windows (7.8.5).
const NAMED: Record<string, number> = {
  Backspace: 0x08, Tab: 0x09, Enter: 0x0d, Pause: 0x13, CapsLock: 0x14, Escape: 0x1b, Space: 0x20,
  PageUp: 0x21, PageDown: 0x22, End: 0x23, Home: 0x24,
  ArrowLeft: 0x25, ArrowUp: 0x26, ArrowRight: 0x27, ArrowDown: 0x28,
  PrintScreen: 0x2c, Insert: 0x2d, Delete: 0x2e,
  MetaLeft: 0x5b, MetaRight: 0x5c, ContextMenu: 0x5d,
  NumpadMultiply: 0x6a, NumpadAdd: 0x6b, NumpadSubtract: 0x6d, NumpadDecimal: 0x6e, NumpadDivide: 0x6f,
  // The same key; Windows has no other number for it.
  NumpadEnter: 0x0d,
  NumLock: 0x90, ScrollLock: 0x91,
  ShiftLeft: 0xa0, ShiftRight: 0xa1, ControlLeft: 0xa2, ControlRight: 0xa3, AltLeft: 0xa4, AltRight: 0xa5,
  Semicolon: 0xba, Equal: 0xbb, Comma: 0xbc, Minus: 0xbd, Period: 0xbe, Slash: 0xbf, Backquote: 0xc0,
  BracketLeft: 0xdb, Backslash: 0xdc, BracketRight: 0xdd, Quote: 0xde, IntlBackslash: 0xe2,
};

/** Virtual key of `KeyboardEvent.code`; `undefined` for keys that a student's computer does not need. */
export function vkOf(code: string): number | undefined {
  const [, kind, name] = /^(Key|Digit|Numpad|F)([A-Z]|\d{1,2})$/.exec(code) ?? [];
  if (kind === undefined || name === undefined) return Object.hasOwn(NAMED, code) ? NAMED[code] : undefined;
  const n = Number(name);
  switch (kind) {
    case "Key":
      return Number.isNaN(n) ? name.charCodeAt(0) : undefined;
    case "Digit":
      return n <= 9 ? 0x30 + n : undefined;
    case "Numpad":
      return n <= 9 ? 0x60 + n : undefined;
    default:
      return n >= 1 && n <= 24 ? 0x6f + n : undefined;
  }
}
