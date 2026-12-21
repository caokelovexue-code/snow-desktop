import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, "..");
const worker = fs.readFileSync(path.resolve(root, "../worker.js"), "utf8").replace(/\r\n/g, "\n");

function extractBlock(startMarker) {
  const start = worker.indexOf(startMarker);
  if (start < 0) throw new Error("missing " + startMarker);
  const contentStart = start + startMarker.length;
  // find closing backtick that ends the template literal (line that is just `; or `;)
  let i = contentStart;
  while (i < worker.length) {
    if (worker[i] === "`") {
      const next = worker.slice(i, i + 3);
      if (next.startsWith("`;")) return worker.slice(contentStart, i);
    }
    i++;
  }
  throw new Error("unclosed block for " + startMarker);
}

const css = extractBlock("const PAGE_CSS = `");
const html = extractBlock("const PAGE_HTML = `");
const js = extractBlock("const APP_JS = String.raw`");

fs.mkdirSync(path.join(root, "src"), { recursive: true });
fs.writeFileSync(path.join(root, "src", "styles.css"), css.trim() + "\n");
fs.writeFileSync(path.join(root, "_extracted_body.html"), html);
fs.writeFileSync(path.join(root, "_extracted_app.js"), js.trim() + "\n");
console.log("ok", { css: css.length, html: html.length, js: js.length });
