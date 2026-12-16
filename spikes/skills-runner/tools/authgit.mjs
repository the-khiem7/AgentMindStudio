// Local git server that requires HTTP basic authentication, for the private-repository proof (SPK-8 item 4).
// Listens on 127.0.0.1 only and serves bare repositories through `git http-backend` (CGI).
// Usage: node authgit.mjs <repo-root> <user> <password> <addr-file> <log-file>
// The log holds the method, the path and the authentication state only; never a credential value.
import http from 'node:http';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const [root, user, pass, portFile, logFile] = process.argv.slice(2);
const execPath = execFileSync('git', ['--exec-path']).toString().trim();
const backend = path.join(execPath, 'git-http-backend.exe');
const expected = 'Basic ' + Buffer.from(`${user}:${pass}`).toString('base64');

function log(line) {
  fs.appendFileSync(logFile, line + '\n');
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1');
  const h = req.headers.authorization;
  const state = !h ? 'none' : h === expected ? 'ok' : 'bad';
  log(`${req.method} ${url.pathname} auth=${state}`);
  if (state !== 'ok') {
    res.writeHead(401, { 'WWW-Authenticate': 'Basic realm="ams-test"', 'Content-Length': '0' });
    res.end();
    return;
  }
  const env = {
    SystemRoot: process.env.SystemRoot,
    PATH: process.env.PATH,
    GIT_PROJECT_ROOT: root,
    GIT_HTTP_EXPORT_ALL: '1',
    REQUEST_METHOD: req.method,
    PATH_INFO: url.pathname,
    QUERY_STRING: url.search.replace(/^\?/, ''),
    CONTENT_TYPE: req.headers['content-type'] || '',
    HTTP_CONTENT_ENCODING: req.headers['content-encoding'] || '',
    REMOTE_USER: user,
    REMOTE_ADDR: '127.0.0.1',
    SERVER_PROTOCOL: 'HTTP/1.1',
  };
  if (req.headers['content-length']) env.CONTENT_LENGTH = req.headers['content-length'];
  const cgi = spawn(backend, [], { env, stdio: ['pipe', 'pipe', 'ignore'] });
  req.pipe(cgi.stdin);
  const chunks = [];
  cgi.stdout.on('data', (c) => chunks.push(c));
  cgi.on('close', () => {
    const out = Buffer.concat(chunks);
    const sep = out.indexOf('\r\n\r\n');
    if (sep < 0) {
      res.writeHead(500);
      res.end();
      return;
    }
    const headers = {};
    let status = 200;
    for (const l of out.subarray(0, sep).toString().split('\r\n')) {
      const i = l.indexOf(':');
      if (i < 0) continue;
      const k = l.slice(0, i).trim();
      const v = l.slice(i + 1).trim();
      if (k.toLowerCase() === 'status') status = parseInt(v, 10);
      else headers[k] = v;
    }
    res.writeHead(status, headers);
    res.end(out.subarray(sep + 4));
  });
});

server.listen(0, '127.0.0.1', () => {
  fs.writeFileSync(portFile, String(server.address().port));
});
