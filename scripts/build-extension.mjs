import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const ROOT = process.cwd();
const EXT_DIR = path.join(ROOT, "extension");
const BUILD_DIR = path.join(EXT_DIR, "build");
const DIST_DIR = path.join(EXT_DIR, "dist");
const ICONS_DIR = path.join(EXT_DIR, "icons");
const ASSETS = ["popup.html", "popup.css"];

function crc32(buf) {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i += 1) {
    crc ^= buf[i];
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function collectRelativeFiles(baseDir, prefix = "") {
  const entries = [];
  for (const item of fs.readdirSync(baseDir, { withFileTypes: true })) {
    const rel = prefix ? `${prefix}/${item.name}` : item.name;
    const full = path.join(baseDir, item.name);
    if (item.isDirectory()) {
      entries.push(...collectRelativeFiles(full, rel));
    } else if (!item.name.endsWith(".xpi")) {
      entries.push({ rel, full });
    }
  }
  return entries;
}

function writeZipArchive(sourceDir, outFile) {
  const files = collectRelativeFiles(sourceDir);
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const { rel, full } of files) {
    const raw = fs.readFileSync(full);
    const compressed = zlib.deflateRawSync(raw);
    const nameBuf = Buffer.from(rel, "utf8");
    const checksum = crc32(raw);

    const localHeader = Buffer.alloc(30);
    localHeader.writeUInt32LE(0x04034b50, 0);
    localHeader.writeUInt16LE(20, 4);
    localHeader.writeUInt16LE(0, 6);
    localHeader.writeUInt16LE(8, 8);
    localHeader.writeUInt16LE(0, 10);
    localHeader.writeUInt16LE(0, 12);
    localHeader.writeUInt32LE(checksum, 14);
    localHeader.writeUInt32LE(compressed.length, 18);
    localHeader.writeUInt32LE(raw.length, 22);
    localHeader.writeUInt16LE(nameBuf.length, 26);
    localHeader.writeUInt16LE(0, 28);

    localParts.push(localHeader, nameBuf, compressed);

    const centralHeader = Buffer.alloc(46);
    centralHeader.writeUInt32LE(0x02014b50, 0);
    centralHeader.writeUInt16LE(20, 4);
    centralHeader.writeUInt16LE(20, 6);
    centralHeader.writeUInt16LE(0, 8);
    centralHeader.writeUInt16LE(8, 10);
    centralHeader.writeUInt16LE(0, 12);
    centralHeader.writeUInt16LE(0, 14);
    centralHeader.writeUInt32LE(checksum, 16);
    centralHeader.writeUInt32LE(compressed.length, 20);
    centralHeader.writeUInt32LE(raw.length, 24);
    centralHeader.writeUInt16LE(nameBuf.length, 28);
    centralHeader.writeUInt16LE(0, 30);
    centralHeader.writeUInt16LE(0, 32);
    centralHeader.writeUInt16LE(0, 34);
    centralHeader.writeUInt16LE(0, 36);
    centralHeader.writeUInt32LE(0, 38);
    centralHeader.writeUInt32LE(offset, 42);

    centralParts.push(centralHeader, nameBuf);
    offset += localHeader.length + nameBuf.length + compressed.length;
  }

  const centralDirBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralDirBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);

  fs.writeFileSync(
    outFile,
    Buffer.concat([...localParts, centralDirBuf, eocd]),
  );
}

function copyDir(src, dest) {
  fs.mkdirSync(dest, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const srcPath = path.join(src, entry.name);
    const destPath = path.join(dest, entry.name);
    if (entry.isDirectory()) {
      copyDir(srcPath, destPath);
    } else {
      fs.copyFileSync(srcPath, destPath);
    }
  }
}

fs.rmSync(BUILD_DIR, { recursive: true, force: true });
fs.rmSync(DIST_DIR, { recursive: true, force: true });

const tscScript = path.join(ROOT, "node_modules", "typescript", "bin", "tsc");
execFileSync(
  process.execPath,
  [tscScript, "-p", path.join(EXT_DIR, "tsconfig.json")],
  {
    stdio: "inherit",
  },
);

for (const target of ["chromium", "firefox"]) {
  const targetDir = path.join(DIST_DIR, target);
  fs.mkdirSync(targetDir, { recursive: true });

  for (const file of fs.readdirSync(BUILD_DIR)) {
    if (file.endsWith(".js")) {
      fs.copyFileSync(path.join(BUILD_DIR, file), path.join(targetDir, file));
    }
  }

  for (const asset of ASSETS) {
    fs.copyFileSync(
      path.join(EXT_DIR, "src", asset),
      path.join(targetDir, asset),
    );
  }

  copyDir(ICONS_DIR, path.join(targetDir, "icons"));
  fs.copyFileSync(
    path.join(EXT_DIR, "manifests", `${target}.json`),
    path.join(targetDir, "manifest.json"),
  );
}

writeZipArchive(
  path.join(DIST_DIR, "firefox"),
  path.join(DIST_DIR, "firefox", "dropdock@dropdock.app.xpi"),
);

// Build Chrome Web Store / Edge Add-ons ready bundle (manifest without `"key"` field)
const chromeStoreDir = path.join(DIST_DIR, "chrome-store");
copyDir(path.join(DIST_DIR, "chromium"), chromeStoreDir);
const storeManifestPath = path.join(chromeStoreDir, "manifest.json");
const storeManifest = JSON.parse(fs.readFileSync(storeManifestPath, "utf8"));
delete storeManifest.key;
fs.writeFileSync(
  storeManifestPath,
  `${JSON.stringify(storeManifest, null, 2)}\n`,
);
writeZipArchive(
  chromeStoreDir,
  path.join(DIST_DIR, "dropdock-chrome-store.zip"),
);
writeZipArchive(
  path.join(DIST_DIR, "chromium"),
  path.join(DIST_DIR, "dropdock-chromium.zip"),
);

process.stdout.write(
  "Built DropDock browser extension targets: extension/dist/chromium, extension/dist/chrome-store, extension/dist/firefox, dropdock@dropdock.app.xpi, dropdock-chrome-store.zip\n",
);
