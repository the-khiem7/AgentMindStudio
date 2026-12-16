// Logging CONNECT proxy for the network observations of the fourth pass.
// Listens on 127.0.0.1 (default: a free listening number), tunnels HTTPS and plain HTTP unchanged, and writes one line per
// connection to <log file>: host and number, bytes from the client, bytes from the server. It never reads the payload
// (HTTPS stays encrypted end to end), so it records which hosts the runner talks to, not what it sends.
// Usage: node connlog.mjs <log file> [listen number]   (prints "LISTEN <n>" on stdout when ready; stop it by killing the process)
import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';

const log = process.argv[2];
const listenPort = Number(process.argv[3] || 0);
const line = (s) => fs.appendFileSync(log, s + '\n');

const server = http.createServer((req, res) => {
  // plain HTTP forward (absolute-form URL)
  let u;
  try { u = new URL(req.url); } catch { res.writeHead(400).end(); return; }
  line(`HTTP ${req.method} ${u.host}${u.pathname}`);
  const up = http.request(req.url, { method: req.method, headers: req.headers }, (r) => {
    res.writeHead(r.statusCode, r.headers);
    r.pipe(res);
  });
  up.on('error', () => res.writeHead(502).end());
  req.pipe(up);
});

server.on('connect', (req, client, head) => {
  const [host, p] = req.url.split(':');
  let up = 0, down = 0;
  const s = net.connect(Number(p || 443), host, () => {
    client.write('HTTP/1.1 200 Connection Established\r\n\r\n');
    if (head && head.length) s.write(head);
    s.pipe(client); client.pipe(s);
  });
  client.on('data', (d) => { up += d.length; });
  s.on('data', (d) => { down += d.length; });
  const done = () => { if (!done.once) { done.once = true; line(`CONNECT ${host}:${p || 443} up=${up} down=${down}`); } };
  s.on('close', done); client.on('close', done);
  s.on('error', () => client.destroy());
  client.on('error', () => s.destroy());
});

server.listen(listenPort, '127.0.0.1', () => console.log(`LISTEN ${server.address().port}`));
