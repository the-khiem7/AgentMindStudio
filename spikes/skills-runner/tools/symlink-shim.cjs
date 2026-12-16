// Preload for the symlink-mode proof (node --require). Models a host where the process cannot create links.
// AMS_SYMLINK_SHIM=file : fs.symlink fails with EPERM unless the type is 'junction' (a standard user without Developer Mode:
//                         file and directory symbolic links fail, directory junctions still work).
// AMS_SYMLINK_SHIM=all  : every fs.symlink fails with EPERM (no link of any kind, for example a volume without reparse points).
// The error mirrors what libuv returns on Windows: code EPERM, errno -4048, syscall symlink.
const fs = require('node:fs');
const mode = process.env.AMS_SYMLINK_SHIM || 'off';
const log = process.env.AMS_SYMLINK_SHIM_LOG;
function denied(type) {
  return mode === 'all' || (mode === 'file' && type !== 'junction');
}
function err(target, path) {
  const e = new Error(`EPERM: operation not permitted, symlink '${target}' -> '${path}'`);
  e.errno = -4048; e.code = 'EPERM'; e.syscall = 'symlink'; e.path = target; e.dest = path;
  return e;
}
function note(kind, target, path, type, ok) {
  if (log) fs.appendFileSync(log, `${ok ? 'ALLOW' : 'DENY '} ${kind} type=${type ?? 'default'}\n`);
}
const origAsync = fs.symlink, origSync = fs.symlinkSync, origPromise = fs.promises.symlink;
fs.symlink = function (target, path, type, cb) {
  if (typeof type === 'function') { cb = type; type = undefined; }
  if (denied(type)) { note('symlink', target, path, type, false); return process.nextTick(cb, err(target, path)); }
  note('symlink', target, path, type, true);
  return origAsync.call(fs, target, path, type, cb);
};
fs.symlinkSync = function (target, path, type) {
  if (denied(type)) { note('symlinkSync', target, path, type, false); throw err(target, path); }
  note('symlinkSync', target, path, type, true);
  return origSync.call(fs, target, path, type);
};
fs.promises.symlink = async function (target, path, type) {
  if (denied(type)) { note('promises.symlink', target, path, type, false); throw err(target, path); }
  note('promises.symlink', target, path, type, true);
  return origPromise.call(fs.promises, target, path, type);
};
