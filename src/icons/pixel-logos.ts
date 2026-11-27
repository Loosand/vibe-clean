import { REAL_APP_PIXELS } from "./real-app-pixels.js";

export interface HarnessIconMeta {
  /** Strictly 1-column Unicode symbol (never 2-col emoji!) for pixel-perfect list alignment */
  symbol: string;
  /** Brand primary hex color */
  color: string;
  /** Optional handcrafted 14x14 grid (when not in REAL_APP_PIXELS) */
  palette?: Record<string, string>;
  grid?: string[];
}

const isColorEnabled =
  process.stdout.isTTY && !process.env.NO_COLOR && process.env.TERM !== "dumb";

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const n = parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function fgHex(hex: string, text: string): string {
  if (!isColorEnabled) return text;
  const [r, g, b] = hexToRgb(hex);
  return `\x1b[38;2;${r};${g};${b}m${text}\x1b[0m`;
}

/**
 * 14x14 true-color brand icons:
 * - Real macOS .app icons (antigravity, codex, cursor, grok, magpie, skills-manager, workbuddy, zed)
 *   are directly sampled from official .icns files in REAL_APP_PIXELS!
 * - Every remaining harness gets a dedicated 14x14 handcrafted brand logo (zero generic gray robots!).
 */
export const HARNESS_ICONS: Record<string, HarnessIconMeta> = {
  // --- Real .app icons from REAL_APP_PIXELS ---
  codex: { symbol: "◈", color: "#10A37F" },
  cursor: { symbol: "▸", color: "#27272A" },
  antigravity: { symbol: "✦", color: "#4285F4" },
  workbuddy: { symbol: "◆", color: "#10B981" },
  zed: { symbol: "❖", color: "#1D4ED8" },
  grok: { symbol: "●", color: "#374151" },
  magpie: { symbol: "▲", color: "#334155" },
  "skills-manager": { symbol: "◈", color: "#0EA5E9" },

  // --- vibeclean own signature mascot logo (gleaming pixel broom + sparkles) ---
  vibeclean: {
    symbol: "✦",
    color: "#06B6D4",
    palette: {
      b: "#0F172A",
      c: "#06B6D4",
      l: "#67E8F9",
      w: "#F59E0B",
      y: "#FDE047",
      s: "#E2E8F0",
    },
    grid: [
      "..bbbbbbbbbb..",
      ".bccccccccccb.",
      "bccccl....yccb",
      "bcccl...yy..cb",
      "bccc...ww.y.cb",
      "bccc..ww....cb",
      "bccc.ww..l..cb",
      "bcccww..lll.cb",
      "bccswws..l..cb",
      "bcyyyyyy....cb",
      "bcywywywy...cb",
      "bcywywywy.y.cb",
      ".bccccccccccb.",
      "..bbbbbbbbbb..",
    ],
  },

  // --- Dedicated authentic 14x14 brand logos for every CLI / non-installed harness ---
  claude: {
    symbol: "✳",
    color: "#D97757",
    palette: { b: "#D97757", d: "#C25E3E", w: "#FFF7ED" },
    grid: [
      "..bbbbbbbbbb..",
      ".bbbbbbbbbbbb.",
      "bbbbbbwwbbbbbb",
      "bbbwbwwwwbwbbb",
      "bbbbwwwwwwbbbb",
      "bbwwbwwwwbwwbb",
      "bbwwwwwwwwwwbb",
      "bbwwwwwwwwwwbb",
      "bbwwbwwwwbwwbb",
      "bbbbwwwwwwbbbb",
      "bbbwbwwwwbwbbb",
      "bbbbbbwwbbbbbb",
      ".bddddddddddbb",
      "..dddddddddd..",
    ],
  },
  marscode: {
    // Trae / MarsCode: bold red-pink geometric mark on sleek dark squircle
    symbol: "▣",
    color: "#FF2D55",
    palette: { k: "#141418", r: "#FF2D55", l: "#FF6B8A", w: "#FFFFFF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkrrrrrrrrrrkk",
      "kkrrrrrrrrrrkk",
      "kkllkkwwkkllkk",
      "kkkkkkwwkkkkkk",
      "kkkkkkwwkkkkkk",
      "kkkkkkwwkkkkkk",
      "kkkkkkwwrrkkkk",
      "kkkkkkwwrrkkkk",
      "kkkkkkwwllkkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  pi: {
    symbol: "π",
    color: "#F59E0B",
    palette: { k: "#1C1917", a: "#F59E0B", y: "#FCD34D" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkkkkkkkkkkk",
      "kkkyyyyyyyykkk",
      "kkkaaaaaaaaakk",
      "kkkkkaakakkkkk",
      "kkkkkaakakkkkk",
      "kkkkkaakakkkkk",
      "kkkkkaakakkkkk",
      "kkkkaaakaaakkk",
      "kkkkaakkkakkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  opencode: {
    symbol: "▣",
    color: "#16A34A",
    palette: { k: "#0F172A", g: "#22C55E", l: "#86EFAC" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkggggggggggkk",
      "kkgkkkkkkkkggk",
      "kkgkllkkkkkggk",
      "kkgkkllkkkkggk",
      "kkgkkkllkkkggk",
      "kkgkkllkkkkggk",
      "kkgkllkllllggk",
      "kkgkkkkkkkkggk",
      "kkggggggggggkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  windsurf: {
    symbol: "≋",
    color: "#0D9488",
    palette: { k: "#042F2E", t: "#14B8A6", l: "#5EEAD4" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkkllllkkkkk",
      "kkkllkkkkllkkk",
      "kkllkkllkkllkk",
      "kktkkttttkktkk",
      "kkkkttttttkkkk",
      "kkttkkttkkttkk",
      "kktkttttttkktk",
      "kkkkkttttkkkkk",
      "kkkttkkkkttkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  copilot: {
    symbol: "◉",
    color: "#7C3AED",
    palette: { k: "#1E1B4B", p: "#8B5CF6", l: "#C4B5FD", w: "#FFFFFF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkppppppkkkk",
      "kkkppppppppkkk",
      "kkppwwwwwwppkk",
      "kkpwppwwppwpkk",
      "kkpwppwwppwpkk",
      "kkppwwwwwwppkk",
      "kkkpllllllpkkk",
      "kkkkppppppkkkk",
      "kkkkppkkppkkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  "kimi-code": {
    symbol: "☾",
    color: "#4F46E5",
    palette: { k: "#111827", i: "#6366F1", w: "#F8FAFC" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkwwkkkkwwkkk",
      "kkkwwkkkwwkkkk",
      "kkkwwkkwwkkkkk",
      "kkkwwkwwkkkkkk",
      "kkkwwwwkkkiikk",
      "kkkwwkwwkiiikk",
      "kkkwwkkwwkiikk",
      "kkkwwkkkwwkkkk",
      "kkkwwkkkkwwkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  qwen: {
    symbol: "❖",
    color: "#615CED",
    palette: { b: "#615CED", l: "#A5B4FC", w: "#FFFFFF" },
    grid: [
      "..bbbbbbbbbb..",
      ".bbbbbbbbbbbb.",
      "bbbbbbwwbbbbbb",
      "bbbbwwllwwbbbb",
      "bbbwwbbbbwwbbb",
      "bbwwbbwwbbwwbb",
      "bbwwbwwwwbwwbb",
      "bbwwbbwwbbwwbb",
      "bbbwwbbbbwwbbb",
      "bbbbwwllwwbbbb",
      "bbbbbbwwbwwbbb",
      "bbbbbbbbbbwwbb",
      ".bbbbbbbbbbbb.",
      "..bbbbbbbbbb..",
    ],
  },
  lingma: {
    symbol: "◈",
    color: "#624AFF",
    palette: { b: "#4F46E5", p: "#7C3AED", w: "#FFFFFF", c: "#38BDF8" },
    grid: [
      "..bbbbbbbbbb..",
      ".bbppppppppbb.",
      "bbppwwwwwwppbb",
      "bppwwppppwwppb",
      "bppwwppppppppb",
      "bppwwppccccppb",
      "bppwwppccccppb",
      "bppwwppppppppb",
      "bppwwppppwwppb",
      "bbppwwwwwwppbb",
      "bbppppppppppbb",
      "bbppppppppppbb",
      ".bbppppppppbb.",
      "..bbbbbbbbbb..",
    ],
  },
  cherrystudio: {
    symbol: "●",
    color: "#E11D48",
    palette: {
      bg: "#FFF1F2",
      r: "#E11D48",
      h: "#FDA4AF",
      g: "#16A34A",
      l: "#4ADE80",
    },
    grid: [
      "..bgbgbgbgbg..",
      ".bgbgbggglbgb.",
      "bgbgbggbggbgbg",
      "bgbggbgbggbgbg",
      "bgbgbggbggbgbg",
      "bgbrrrbgbrrrbg",
      "bbrhrrbbbrhrrb",
      "bbrrrrbbbrrrrb",
      "bbrrrrbbbrrrrb",
      "bgbrrrbgbrrrbg",
      "bgbggbgbgbgbgb",
      "bgbgbgbgbgbgbg",
      ".bgbgbgbgbgbg.",
      "..bgbgbgbgbg..",
    ].map((r) => r.replace(/bg/g, "s")), // normalized below
  },
  alma: {
    symbol: "✧",
    color: "#DB2777",
    palette: { b: "#9D174D", p: "#EC4899", w: "#FDF2F8" },
    grid: [
      "..bbbbbbbbbb..",
      ".bppppppppppb.",
      "bppppwwwwppppb",
      "bpppwwppwwpppb",
      "bppwwppppwwppb",
      "bppwwppppwwppb",
      "bppwwwwwwwwppb",
      "bppwwwwwwwwppb",
      "bppwwppppwwppb",
      "bppwwppppwwppb",
      "bppppppppppppb",
      "bppppppppppppb",
      ".bppppppppppb.",
      "..bbbbbbbbbb..",
    ],
  },
  zcode: {
    symbol: "▤",
    color: "#0284C7",
    palette: { k: "#0C4A6E", c: "#38BDF8", w: "#F0F9FF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkwwwwwwwwwwkk",
      "kkccccccccwwkk",
      "kkkkkkkkkwwkkk",
      "kkkkkkkkwwkkkk",
      "kkkkkkkwwkkkkk",
      "kkkkkkwwkkkkkk",
      "kkkkkwwkkkkkkk",
      "kkkkwwcccccccc",
      "kkwwwwwwwwwwkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  liveagent: {
    symbol: "●",
    color: "#EF4444",
    palette: { k: "#18181B", r: "#EF4444", p: "#FCA5A5", w: "#FFFFFF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkrrrrrrkkkk",
      "kkkrrpppprrkkk",
      "kkrppwwwwpprkk",
      "kkrpwwrrwwprkk",
      "kkrpwrrrrwprkk",
      "kkrpwrrrrwprkk",
      "kkrpwwrrwwprkk",
      "kkrppwwwwpprkk",
      "kkkrrpppprrkkk",
      "kkkkrrrrrrkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  "craft-agent": {
    symbol: "◆",
    color: "#2563EB",
    palette: { b: "#1E40AF", l: "#60A5FA", w: "#FFFFFF" },
    grid: [
      "..bbbbbbbbbb..",
      ".bbbbbbbbbbbb.",
      "bbbwwwwwwllbbb",
      "bbbwwwwwwlllbb",
      "bbbwwbbbbwwbbb",
      "bbbwwbbbbbbbbb",
      "bbbwwbbbbbbbbb",
      "bbbwwbbbbbbbbb",
      "bbbwwbbbbwwbbb",
      "bbbwwwwwwwwbbb",
      "bbbwwwwwwwwbbb",
      "bbbbbbbbbbbbbb",
      ".bbbbbbbbbbbb.",
      "..bbbbbbbbbb..",
    ],
  },
  kiro: {
    symbol: "◈",
    color: "#8B5CF6",
    palette: { k: "#1E1B4B", p: "#8B5CF6", w: "#FFFFFF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkppppppkkkk",
      "kkkppppppppkkk",
      "kkppwwwwwwppkk",
      "kkppwwppwwppkk",
      "kkppwwwwwwppkk",
      "kkppppppppppkk",
      "kkppppppppppkk",
      "kkppkpppkpppkk",
      "kkppkkpkkkppkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  "roo-cline": {
    symbol: "◆",
    color: "#059669",
    palette: { k: "#064E3B", g: "#10B981", w: "#ECFDF5" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkggggggggkkk",
      "kkggggggggggkk",
      "kkggwwwwwwggkk",
      "kkgwwggggwwgkk",
      "kkggwwwwwwggkk",
      "kkggggggggggkk",
      "kkkggkkkkggkkk",
      "kkkggggggggkkk",
      "kkkkggggggkkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  lmstudio: {
    symbol: "▣",
    color: "#4338CA",
    palette: { k: "#1E1B4B", b: "#6366F1", w: "#E0E7FF" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkwwkkwwkkwwkk",
      "kkwwkkwwwkwwkk",
      "kkwwkkwwwwwwkk",
      "kkwwkkwwbbwwkk",
      "kkwwkkwwkkwwkk",
      "kkwwkkwwkkwwkk",
      "kkwwkkwwkkwwkk",
      "kkwwwwwkkkwwkk",
      "kkbbbbbbbbbbkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  "agent-browser": {
    symbol: "◎",
    color: "#0284C7",
    palette: { b: "#0369A1", c: "#38BDF8", w: "#F0F9FF" },
    grid: [
      "..bbbbbbbbbb..",
      ".bbbbbbbbbbbb.",
      "bbcccccccccccc",
      "bbwwcwwcwwccbb",
      "bbbbbbbbbbbbbb",
      "bbbbwwwwwwbbbb",
      "bbbwwbwwbwwbbb",
      "bbbwwwwwwwwbbb",
      "bbbwwbwwbwwbbb",
      "bbbbwwwwwwbbbb",
      "bbbbbbbbbbbbbb",
      "bbbbbbbbbbbbbb",
      ".bbbbbbbbbbbb.",
      "..bbbbbbbbbb..",
    ],
  },
  t3: {
    symbol: "▪",
    color: "#6D28D9",
    palette: { k: "#18181B", p: "#A855F7", w: "#FAFAFA" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkwwwwkkppppkk",
      "kkwwwwkkppppkk",
      "kkkwwkkkkkppkk",
      "kkkwwkkkppppkk",
      "kkkwwkkkppppkk",
      "kkkwwkkkkkppkk",
      "kkkwwkkkkkppkk",
      "kkkwwkkkppppkk",
      "kkkwwkkkppppkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  headroom: {
    symbol: "▪",
    color: "#475569",
    palette: { k: "#0F172A", c: "#38BDF8", b: "#818CF8" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkkkkbbkkkkkk",
      "kkkkkkbbkkkkkk",
      "kkkkccbbcckkkk",
      "kkbbccbbccbbkk",
      "kkbbccbbccbbkk",
      "kkbbccbbccbbkk",
      "kkkkccbbcckkkk",
      "kkkkkkbbkkkkkk",
      "kkkkkkbbkkkkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  "agents-shared": {
    symbol: "◎",
    color: "#64748B",
    palette: { k: "#334155", s: "#94A3B8", w: "#F8FAFC" },
    grid: [
      "..kkkkkkkkkk..",
      ".kkkkkkkkkkkk.",
      "kkkksssssskkkk",
      "kkksskkkksskkk",
      "kksskkwwkksskk",
      "kkskkwwwwkkskk",
      "kkskkwkkwkkskk",
      "kkskkwwwwkkskk",
      "kksskkwwkksskk",
      "kkksskkkksskkk",
      "kkkksssssskkkk",
      "kkkkkkkkkkkkkk",
      ".kkkkkkkkkkkk.",
      "..kkkkkkkkkk..",
    ],
  },
  // --- Developer cache tools (rendered as HD PNG in Otty/Kitty/iTerm2; crisp 1-col symbols in list) ---
  "dev-xcode": { symbol: "◆", color: "#2563EB" },
  "dev-pnpm": { symbol: "▣", color: "#F59E0B" },
  "dev-bun": { symbol: "●", color: "#D97706" },
  "dev-npm": { symbol: "▣", color: "#DC2626" },
  "dev-yarn": { symbol: "◈", color: "#0284C7" },
  "dev-homebrew": { symbol: "◆", color: "#EA580C" },
  "dev-python": { symbol: "❖", color: "#2563EB" },
  "dev-go": { symbol: "◈", color: "#06B6D4" },
  "dev-rust": { symbol: "◉", color: "#EA580C" },
  "dev-browser": { symbol: "◎", color: "#10B981" },
  "dev-apple-pkg": { symbol: "◆", color: "#F97316" },
  "dev-jvm": { symbol: "▣", color: "#0F766E" },
  project: {
    // Classic macOS blue folder pixel icon for project-level Skills & MCPs
    symbol: "▸",
    color: "#3B82F6",
    palette: { d: "#2563EB", b: "#60A5FA", l: "#93C5FD" },
    grid: [
      "..............",
      ".ddddd........",
      "ddddddd.......",
      "dbbbbbbbbbbb..",
      "dlllllllllllb.",
      "dbbbbbbbbbbbb.",
      "dbbbbbbbbbbbb.",
      "dbbbbbbbbbbbb.",
      "dbbbbbbbbbbbb.",
      "dbbbbbbbbbbbb.",
      "ddddddddddddd.",
      ".ddddddddddd..",
      "..............",
      "..............",
    ],
  },
};

// Fix Cherry Studio clean 14x14 cherry pixel art directly
HARNESS_ICONS.cherrystudio = {
  symbol: "●",
  color: "#E11D48",
  palette: { s: "#FFF1F2", r: "#E11D48", h: "#FDA4AF", g: "#16A34A", l: "#4ADE80" },
  grid: [
    "..ssssssssss..",
    ".ssssssggglss.",
    "ssssssggssggss",
    "sssssggsssggss",
    "ssssggssssggss",
    "sssrrrssssrrrs",
    "ssrhrrrssrhrrs",
    "ssrrrrrssrrrrs",
    "ssrrrrrssrrrrs",
    "sssrrrssssrrrs",
    "ssssssssssssss",
    "ssssssssssssss",
    ".ssssssssssss.",
    "..ssssssssss..",
  ],
};

export function getHarnessIconMeta(harnessId: string): HarnessIconMeta {
  const clean = harnessId.replace(/^auto-/, "");
  return HARNESS_ICONS[harnessId] ?? HARNESS_ICONS[clean] ?? HARNESS_ICONS["agents-shared"];
}

/**
 * Strictly 1-column colored inline badge for list rows.
 */
export function renderInlineIcon(harnessId: string): string {
  const def = getHarnessIconMeta(harnessId);
  return fgHex(def.color, def.symbol);
}

function resolveColorGrid(harnessId: string): string[][] {
  if (REAL_APP_PIXELS[harnessId]) {
    return REAL_APP_PIXELS[harnessId];
  }
  const meta = getHarnessIconMeta(harnessId);
  const grid = meta.grid ?? HARNESS_ICONS.project.grid!;
  const palette = meta.palette ?? HARNESS_ICONS.project.palette!;
  return grid.map((row) =>
    [...row].map((ch) => (ch === "." ? "" : palette[ch] ?? ""))
  );
}

/**
 * Render a 14x14 pixel-art logo as 7 crisp terminal rows using Unicode half-blocks (▀/▄/█)
 * with exact 24-bit RGB foreground & background colors.
 */
export function renderPixelLogo(harnessId: string): string[] {
  const matrix = resolveColorGrid(harnessId);
  const height = matrix.length;
  const width = matrix[0]?.length ?? 14;
  const rows: string[] = [];

  for (let y = 0; y < height; y += 2) {
    const topRow = matrix[y] ?? [];
    const botRow = matrix[y + 1] ?? [];
    let line = "";

    for (let x = 0; x < width; x++) {
      const topHex = topRow[x] || "";
      const botHex = botRow[x] || "";

      if (!isColorEnabled) {
        if (topHex && botHex) line += "█";
        else if (topHex) line += "▀";
        else if (botHex) line += "▄";
        else line += " ";
        continue;
      }

      if (topHex && botHex) {
        if (topHex === botHex) {
          const [r, g, b] = hexToRgb(topHex);
          line += `\x1b[38;2;${r};${g};${b}m█\x1b[0m`;
        } else {
          const [tr, tg, tb] = hexToRgb(topHex);
          const [br, bg, bb] = hexToRgb(botHex);
          line += `\x1b[38;2;${tr};${tg};${tb}m\x1b[48;2;${br};${bg};${bb}m▀\x1b[0m`;
        }
      } else if (topHex) {
        const [r, g, b] = hexToRgb(topHex);
        line += `\x1b[38;2;${r};${g};${b}m▀\x1b[0m`;
      } else if (botHex) {
        const [r, g, b] = hexToRgb(botHex);
        line += `\x1b[38;2;${r};${g};${b}m▄\x1b[0m`;
      } else {
        line += " ";
      }
    }

    rows.push(line);
  }

  return rows;
}
