import type { SafeCacheRule } from "../types.js";

export interface DevCacheToolRule {
  id: string;
  name: string;
  summary: string;
  caches: SafeCacheRule[];
}

/**
 * 常见开发缓存规则库（100% 可安全重建，不影响源码与配置）
 */
export const DEV_CACHE_REGISTRY: DevCacheToolRule[] = [
  {
    id: "dev-xcode",
    name: "Xcode 构建与模拟器缓存",
    summary: "DerivedData 与模拟器缓存，删除后下次编译会自动重建",
    caches: [
      { relPath: "Library/Developer/Xcode/DerivedData", childrenOnly: true },
      { relPath: "Library/Developer/CoreSimulator/Caches", childrenOnly: true },
    ],
  },
  {
    id: "dev-pnpm",
    name: "pnpm 依赖包缓存",
    summary: "全局 pnpm store，清理后下次 pnpm install 会重新下载所需依赖",
    caches: [
      { relPath: "Library/pnpm/store" },
      { relPath: ".pnpm-store" },
    ],
  },
  {
    id: "dev-bun",
    name: "Bun 安装缓存",
    summary: "Bun 包下载缓存，清理后下次安装自动重新拉取",
    caches: [{ relPath: ".bun/install/cache" }],
  },
  {
    id: "dev-npm",
    name: "npm / npx 缓存",
    summary: "npm 下载缓存与 npx 临时包缓存，可随时安全清理",
    caches: [
      { relPath: ".npm/_cacache" },
      { relPath: ".npm/_npx" },
    ],
  },
  {
    id: "dev-yarn",
    name: "Yarn 缓存",
    summary: "Yarn 全局下载缓存",
    caches: [
      { relPath: "Library/Caches/Yarn" },
      { relPath: ".yarn/cache" },
    ],
  },
  {
    id: "dev-homebrew",
    name: "Homebrew 下载缓存",
    summary: "brew 安装软件后遗留的安装包缓存，删了完全不影响已装软件",
    caches: [{ relPath: "Library/Caches/Homebrew" }],
  },
  {
    id: "dev-python",
    name: "Python / uv / pip 缓存",
    summary: "uv 与 pip 的 wheel/包下载缓存，可随时安全清理",
    caches: [
      { relPath: ".cache/uv" },
      { relPath: "Library/Caches/pip" },
      { relPath: ".cache/pip" },
    ],
  },
  {
    id: "dev-go",
    name: "Go 编译缓存",
    summary: "go-build 编译产物缓存，删了不影响源码与已装工具",
    caches: [
      { relPath: "Library/Caches/go-build" },
      { relPath: ".cache/go-build" },
    ],
  },
  {
    id: "dev-rust",
    name: "Rust / Cargo 缓存",
    summary: "Cargo crate 下载压缩包缓存，不影响已编译项目",
    caches: [
      { relPath: ".cargo/registry/cache" },
      { relPath: ".cargo/git/db" },
    ],
  },
  {
    id: "dev-browser",
    name: "Playwright / Puppeteer 浏览器",
    summary: "自动化测试下载的无头浏览器内核（常占数 GB），用时会自动重下",
    caches: [
      { relPath: "Library/Caches/ms-playwright" },
      { relPath: ".cache/ms-playwright" },
      { relPath: ".cache/puppeteer" },
    ],
  },
  {
    id: "dev-apple-pkg",
    name: "CocoaPods / SwiftPM 缓存",
    summary: "iOS/macOS 依赖下载缓存",
    caches: [
      { relPath: "Library/Caches/CocoaPods" },
      { relPath: "Library/Caches/org.swift.swiftpm" },
    ],
  },
  {
    id: "dev-jvm",
    name: "Gradle 缓存",
    summary: "Gradle 本地构建缓存",
    caches: [{ relPath: ".gradle/caches" }],
  },
];
