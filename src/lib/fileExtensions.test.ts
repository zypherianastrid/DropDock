import { describe, expect, it } from "vitest";
import {
  resolveFileTypeMeta,
  SUPPORTED_EXTENSION_COUNT,
} from "./fileExtensions";

describe("File Extension Catalog & Per-Extension Metadata", () => {
  it("supports hundreds of extensions across distinct families", () => {
    expect(SUPPORTED_EXTENSION_COUNT).toBeGreaterThanOrEqual(250);

    const cases = [
      {
        file: "archive.7z",
        category: "compressed",
        family: "archive",
        tag: "7Z",
      },
      {
        file: "ubuntu.iso",
        category: "compressed",
        family: "disc",
        tag: "ISO",
      },
      {
        file: "setup.msi",
        category: "applications",
        family: "installer",
        tag: "MSI",
      },
      {
        file: "app.apk",
        category: "applications",
        family: "mobile",
        tag: "APK",
      },
      {
        file: "deploy.ps1",
        category: "applications",
        family: "terminal",
        tag: "PS1",
      },
      { file: "report.pdf", category: "documents", family: "pdf", tag: "PDF" },
      {
        file: "sheet.xlsx",
        category: "documents",
        family: "spreadsheet",
        tag: "XLSX",
      },
      {
        file: "slides.pptx",
        category: "documents",
        family: "presentation",
        tag: "PPTX",
      },
      {
        file: "novel.epub",
        category: "documents",
        family: "ebook",
        tag: "EPUB",
      },
      {
        file: "subs.srt",
        category: "documents",
        family: "subtitle",
        tag: "SRT",
      },
      { file: "movie.mkv", category: "media", family: "video", tag: "MKV" },
      { file: "track.flac", category: "media", family: "audio", tag: "FLAC" },
      { file: "raw_shot.cr3", category: "media", family: "image", tag: "CR3" },
      { file: "ui.fig", category: "media", family: "vector", tag: "FIG" },
      { file: "mesh.glb", category: "media", family: "model3d", tag: "GLB" },
      {
        file: "typeface.woff2",
        category: "documents",
        family: "font",
        tag: "WOF2".slice(0, 4),
      },
      { file: "main.rs", category: "documents", family: "code", tag: "RS" },
      {
        file: "data.sqlite",
        category: "others",
        family: "database",
        tag: "SQL",
      },
      { file: "cert.pem", category: "others", family: "security", tag: "PEM" },
      { file: "llama.gguf", category: "others", family: "ai", tag: "GGUF" },
      {
        file: "dist.torrent",
        category: "others",
        family: "torrent",
        tag: "TORR",
      },
    ] as const;

    for (const tc of cases) {
      const meta = resolveFileTypeMeta(tc.file);
      expect(meta.category).toBe(tc.category);
      expect(meta.family).toBe(tc.family);
      expect(meta.shortTag.length).toBeGreaterThan(0);
      expect(meta.typeLabel).toContain(".");
    }
  });
});
