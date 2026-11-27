const isColorEnabled =
  process.stdout.isTTY && !process.env.NO_COLOR && process.env.TERM !== "dumb";

const wrap = (open: string, close = "\x1b[0m") => (s: string) =>
  isColorEnabled ? `${open}${s}${close}` : s;

export const c = {
  reset: "\x1b[0m",
  bold: wrap("\x1b[1m"),
  dim: wrap("\x1b[2m"),
  italic: wrap("\x1b[3m"),
  underline: wrap("\x1b[4m"),
  inverse: wrap("\x1b[7m"),

  red: wrap("\x1b[31m"),
  green: wrap("\x1b[32m"),
  yellow: wrap("\x1b[33m"),
  blue: wrap("\x1b[34m"),
  magenta: wrap("\x1b[35m"),
  cyan: wrap("\x1b[36m"), 
  white: wrap("\x1b[37m"),
  gray: wrap("\x1b[90m"),

  bgBlue: wrap("\x1b[44m"),
  bgCyan: wrap("\x1b[46m"),
  bgGreen: wrap("\x1b[42m"),
  bgYellow: wrap("\x1b[43m"),
  bgRed: wrap("\x1b[41m"),
  bgGray: wrap("\x1b[100m"),
};

export function stripAnsi(str: string): string {
  return str.replace(/\x1b\[[0-9;]*m/g, "");
}

export function visualWidth(str: string): number {
  const plain = stripAnsi(str);
  let width = 0;
  for (const ch of plain) {
    const code = ch.codePointAt(0) ?? 0;
    // Rough CJK & wide char check
    if (
      (code >= 0x1100 && code <= 0x115f) ||
      (code >= 0x2e80 && code <= 0xa4cf) ||
      (code >= 0xac00 && code <= 0xd7a3) ||
      (code >= 0xf900 && code <= 0xfaff) ||
      (code >= 0xfe10 && code <= 0xfe19) ||
      (code >= 0xfe30 && code <= 0xfe6f) ||
      (code >= 0xff00 && code <= 0xff60) ||
      (code >= 0xffe0 && code <= 0xffe6) ||
      (code >= 0x1f300 && code <= 0x1faff)
    ) {
      width += 2;
    } else {
      width += 1;
    }
  }
  return width;
}

export function truncateVisual(str: string, maxWidth: number): string {
  if (maxWidth <= 1) return "";
  if (visualWidth(str) <= maxWidth) return str;
  const plain = stripAnsi(str);
  let out = "";
  let w = 0;
  for (const ch of plain) {
    const cw = visualWidth(ch);
    if (w + cw > maxWidth - 1) break;
    out += ch;
    w += cw;
  }
  return out + "…";
}

export function padVisual(str: string, targetWidth: number, align: "left" | "right" = "left"): string {
  const truncated = truncateVisual(str, targetWidth);
  const w = visualWidth(truncated);
  const pad = Math.max(0, targetWidth - w);
  return align === "right" ? " ".repeat(pad) + truncated : truncated + " ".repeat(pad);
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}
