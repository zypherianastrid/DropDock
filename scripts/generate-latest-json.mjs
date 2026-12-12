import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const pkg = JSON.parse(
  fs.readFileSync(path.join(root, "package.json"), "utf8"),
);
const version = pkg.version;
const nsisDir = path.join(root, "target", "release", "bundle", "nsis");
const installerName = `DropDock_${version}_x64-setup.exe`;
const installerPath = path.join(nsisDir, installerName);
const sigPath = `${installerPath}.sig`;

if (!fs.existsSync(installerPath)) {
  throw new Error(`Missing NSIS installer: ${installerPath}`);
}
if (!fs.existsSync(sigPath)) {
  throw new Error(
    `Missing updater signature file (${sigPath}). Ensure TAURI_SIGNING_PRIVATE_KEY is set before building.`,
  );
}

const signature = fs.readFileSync(sigPath, "utf8").trim();
const notes =
  process.argv[2]?.trim() ||
  `DropDock v${version} — Confirmation Mini Window before download, Remember this path rule memory, Schedule clock quick action, IDM-style Link Grabber, persistent Mini Window behavior, and signed updater feed.`;

const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: {
    "windows-x86_64": {
      signature,
      url: `https://github.com/zypherianastrid/DropDock/releases/download/v${version}/${installerName}`,
    },
  },
};

const outPath = path.join(nsisDir, "latest.json");
fs.writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
process.stdout.write(`[DropDock] Wrote signed updater manifest: ${outPath}\n`);
