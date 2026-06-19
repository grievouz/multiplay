// Convert an ANSI-styled string into segments the TUI can render as inline
// styled <span>s inside a <text>.
import Anser from "anser";
import { TextAttributes } from "@opentui/core";

export type AnsiSegment = {
  text: string;
  fg?: string;
  bg?: string;
  attributes: number;
};

const toHexByte = (n: string) => parseInt(n, 10).toString(16).padStart(2, "0");

// anser emits colors as "R, G, B" strings (e.g. "204, 0, 0"). Convert to hex.
function toHex(raw: string | null | undefined): string | undefined {
  if (!raw) return undefined;
  if (raw.startsWith("#")) return raw;
  const m = raw.match(/^(\d+),\s*(\d+),\s*(\d+)$/);
  if (!m) return undefined;
  return `#${toHexByte(m[1])}${toHexByte(m[2])}${toHexByte(m[3])}`;
}

// Fallback ANSI CSI stripper. Built at runtime from String.fromCharCode so
// the source file stays clear of literal control bytes (oxlint hates them
// in regex literals).
const ESC = String.fromCharCode(0x1b);
const ANSI_CSI = new RegExp(`${ESC}\\[[0-9;]*[A-Za-z]`, "g");

export function parseAnsi(input: string): AnsiSegment[] {
  try {
    const chunks = Anser.ansiToJson(input, { remove_empty: true });
    return chunks.map((c) => {
      let attributes = 0;
      const deco = c.decoration ?? "";
      if (deco.includes("bold")) attributes |= TextAttributes.BOLD;
      if (deco.includes("dim")) attributes |= TextAttributes.DIM;
      if (deco.includes("italic")) attributes |= TextAttributes.ITALIC;
      if (deco.includes("underline")) attributes |= TextAttributes.UNDERLINE;
      return {
        text: c.content,
        fg: toHex(c.fg),
        bg: toHex(c.bg),
        attributes,
      };
    });
  } catch {
    const stripped = input.replace(ANSI_CSI, "");
    return [{ text: stripped, attributes: 0 }];
  }
}
