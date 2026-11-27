import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export type ImageProtocol = "kitty" | "iterm" | "pixel";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
// dist/icons/terminal-image.js -> ../../assets/icons
const ASSETS_ICONS_DIR = path.resolve(__dirname, "../../assets/icons");

const pngBase64Cache = new Map<string, string | null>();
let cachedProtocol: ImageProtocol | null = null;

export function getAssetsIconsDir(): string {
  return ASSETS_ICONS_DIR;
}

export function loadIconPngBase64(harnessId: string): string | null {
  if (pngBase64Cache.has(harnessId)) {
    return pngBase64Cache.get(harnessId) ?? null;
  }

  const clean = harnessId.replace(/^auto-/, "");
  const candidates = [
    path.join(ASSETS_ICONS_DIR, `${harnessId}.png`),
    path.join(ASSETS_ICONS_DIR, `${clean}.png`),
    path.join(ASSETS_ICONS_DIR, "agents-shared.png"),
  ];

  for (const p of candidates) {
    try {
      const buf = fs.readFileSync(p);
      const b64 = buf.toString("base64");
      pngBase64Cache.set(harnessId, b64);
      return b64;
    } catch {
      // try next
    }
  }
  pngBase64Cache.set(harnessId, null);
  return null;
}

function probeKittyGraphics(timeoutMs = 70): Promise<boolean> {
  if (!process.stdin.isTTY || !process.stdout.isTTY) {
    return Promise.resolve(false);
  }
  return new Promise((resolve) => {
    const stdin = process.stdin;
    const wasRaw = stdin.isRaw;
    let buf = "";
    let settled = false;

    const done = (ok: boolean) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      stdin.removeListener("data", onData);
      if (stdin.isTTY) stdin.setRawMode(Boolean(wasRaw));
      stdin.pause();
      resolve(ok);
    };

    const onData = (chunk: Buffer | string) => {
      buf += chunk.toString("utf8");
      if (buf.includes("_Gi=31337;OK")) {
        done(true);
      } else if (buf.includes("_Gi=31337;")) {
        done(false);
      }
    };

    const timer = setTimeout(() => done(false), timeoutMs);
    stdin.setRawMode(true);
    stdin.resume();
    stdin.on("data", onData);
    // Kitty graphics query: 1x1 RGB pixel probe
    process.stdout.write("\x1b_Gi=31337,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
  });
}

export async function detectImageProtocol(
  override?: string
): Promise<ImageProtocol> {
  const forced = (override || process.env.VIBECLEAN_ICONS || "").toLowerCase();
  if (forced === "kitty" || forced === "iterm" || forced === "pixel") {
    cachedProtocol = forced;
    return forced;
  }
  if (cachedProtocol) return cachedProtocol;

  if (!process.stdout.isTTY) {
    cachedProtocol = "pixel";
    return "pixel";
  }

  const termProgram = (process.env.TERM_PROGRAM || "").toLowerCase();
  const term = (process.env.TERM || "").toLowerCase();
  const hasOttyEnv = Object.keys(process.env).some((k) =>
    k.toUpperCase().startsWith("OTTY")
  );

  // Known Kitty Graphics Protocol terminals (Otty, Ghostty, Kitty, WezTerm)
  if (
    hasOttyEnv ||
    termProgram.includes("otty") ||
    termProgram.includes("ghostty") ||
    termProgram.includes("kitty") ||
    termProgram.includes("wezterm") ||
    term.includes("kitty") ||
    term.includes("ghostty") ||
    Boolean(process.env.KITTY_WINDOW_ID) ||
    Boolean(process.env.GHOSTTY_RESOURCES_DIR)
  ) {
    cachedProtocol = "kitty";
    return "kitty";
  }

  // Known iTerm2 OSC 1337 terminals
  if (
    termProgram.includes("iterm") ||
    termProgram.includes("warp") ||
    termProgram.includes("vscode") ||
    termProgram.includes("cursor") ||
    termProgram.includes("tabby") ||
    termProgram.includes("hyper")
  ) {
    cachedProtocol = "iterm";
    return "iterm";
  }

  // Apple Terminal.app explicitly does not support Kitty or OSC 1337
  if (termProgram === "apple_terminal") {
    cachedProtocol = "pixel";
    return "pixel";
  }

  // Fallback: active 70ms Kitty Graphics capability probe (catches Otty & custom terminals)
  const supportsKitty = await probeKittyGraphics(70);
  cachedProtocol = supportsKitty ? "kitty" : "pixel";
  return cachedProtocol;
}

export function clearTerminalImagesSeq(protocol: ImageProtocol): string {
  if (protocol === "kitty") {
    return "\x1b_Ga=d,d=A,q=2\x1b\\";
  }
  return "";
}

/**
 * Emit terminal escape sequence to display the harness's crisp 1:1 square PNG icon
 * at (row1Based, col1Based). Only `rows` is specified so the terminal preserves exact 1:1 aspect ratio!
 */
export function renderPngAtSeq(
  protocol: ImageProtocol,
  harnessId: string,
  row1Based: number,
  col1Based: number,
  rows = 5
): string | null {
  if (protocol === "pixel") return null;
  const b64 = loadIconPngBase64(harnessId);
  if (!b64) return null;

  const move = `\x1b[${row1Based};${col1Based}H`;

  if (protocol === "kitty") {
    const CHUNK = 4096;
    let out = move;
    for (let i = 0; i < b64.length; i += CHUNK) {
      const slice = b64.slice(i, i + CHUNK);
      const more = i + CHUNK < b64.length ? 1 : 0;
      if (i === 0) {
        // Omit `c=` so Kitty/Otty automatically calculates width to preserve exact 1:1 square ratio!
        out += `\x1b_Ga=T,f=100,r=${rows},C=1,q=2,m=${more};${slice}\x1b\\`;
      } else {
        out += `\x1b_Gm=${more},q=2;${slice}\x1b\\`;
      }
    }
    return out;
  }

  if (protocol === "iterm") {
    return `${move}\x1b]1337;File=inline=1;width=auto;height=${rows};preserveAspectRatio=1:${b64}\x07`;
  }

  return null;
}
