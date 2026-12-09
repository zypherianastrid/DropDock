import fs from "node:fs";
import path from "node:path";
import ts from "typescript";

const ROOT = process.cwd();
const SRC_DIR = path.join(ROOT, "src");
const UI_DIR = path.join(SRC_DIR, "ui");

const FORBIDDEN_RAW_TAGS = new Set([
  "button",
  "input",
  "select",
  "textarea",
  "dialog",
  "details",
  "progress",
  "meter",
  "table",
]);

function collectFiles(dir) {
  const results = [];
  if (!fs.existsSync(dir)) return results;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...collectFiles(full));
    } else if (/\.(tsx|jsx)$/.test(entry.name)) {
      results.push(full);
    }
  }
  return results;
}

const violations = [];
const files = collectFiles(SRC_DIR);

for (const file of files) {
  const normalized = path.normalize(file);
  const insideUi =
    normalized === UI_DIR || normalized.startsWith(UI_DIR + path.sep);
  if (insideUi) continue;

  const content = fs.readFileSync(file, "utf8");
  const sourceFile = ts.createSourceFile(
    file,
    content,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TSX,
  );

  function visit(node) {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const tagName = node.tagName.getText(sourceFile);
      if (FORBIDDEN_RAW_TAGS.has(tagName)) {
        const { line, character } = sourceFile.getLineAndCharacterOfPosition(
          node.getStart(sourceFile),
        );
        violations.push(
          `${path.relative(ROOT, file)}:${line + 1}:${character + 1} — raw <${tagName}> is forbidden outside src/ui/`,
        );
      }
    }
    ts.forEachChild(node, visit);
  }

  visit(sourceFile);
}

if (violations.length > 0) {
  console.error(`UI primitive guard failed:\n${violations.join("\n")}`);
  process.exit(1);
}
