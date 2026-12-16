// Calls the runner's own `downloadSource` (the code behind direct archive and skill-file URLs) on a local URL.
// The CLI routes only GitHub and GitLab artifact hosts to this code, so a local listener cannot reach it through
// the command line. Usage: node dlprobe.mjs <runner-folder> <url> <extract-limit-bytes?>
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';

const [runner, url] = process.argv.slice(2);
const mod = await import(pathToFileURL(path.join(runner, 'node_modules/skills/dist/_chunks/concurrency.mjs')).href);
function list(dir, base = dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    const rel = path.relative(base, p).replaceAll('\\', '/');
    if (e.isSymbolicLink()) out.push(rel + ' [link]');
    else if (e.isDirectory()) list(p, base, out);
    else out.push(rel);
  }
  return out;
}
try {
  const r = await mod.downloadSource(url);
  const files = list(r.rootDir).sort();
  console.log(JSON.stringify({ ok: true, kind: r.kind, files }));
  fs.rmSync(r.tempDir, { recursive: true, force: true });
} catch (e) {
  console.log(JSON.stringify({ ok: false, code: e?.code ?? null, message: String(e?.message ?? e).split('\n')[0].slice(0, 160) }));
}
