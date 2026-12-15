//! S1 to S6. Run: cargo test --release --test s1_s6_secrets -- --nocapture --test-threads=1
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

use keyring_core::{Entry, Error};
use secrecy::{ExposeSecret, SecretString};
use secrets_logging::{dpapi, mem, sentinel};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn init() {
    keyring_core::set_default_store(windows_native_keyring_store::Store::new().unwrap());
}

fn local() -> HashMap<&'static str, &'static str> {
    HashMap::from([("persistence", "Local")])
}

fn err_code(e: &Error) -> String {
    // map to a stable, secret-free code
    match e {
        Error::NoEntry => "no_entry".into(),
        Error::TooLong(_, _) => "too_long".into(),
        Error::BadEncoding(_) => "bad_encoding".into(),
        Error::Invalid(_, _) => "invalid".into(),
        Error::NoStorageAccess(_) => "no_storage_access".into(),
        Error::PlatformFailure(_) => "platform_failure".into(),
        _ => "other".into(),
    }
}

fn cmdkey_list() -> String {
    let o = Command::new("cmdkey").arg("/list:AMS-SPIKE*").output().unwrap();
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn s1_s2_s3_credential_manager() {
    init();
    let s = sentinel();
    let e = Entry::new_with_modifiers("svc", "AMS-SPIKE-u1", &local()).unwrap();
    e.set_password(&s).unwrap();
    assert_eq!(e.get_password().unwrap(), s);
    println!("RESULT S1.1 round trip with persistence=Local modifier: set_password, get_password equal=true");
    // S2 persistence label
    let attrs = e.get_attributes().unwrap();
    let mut keys: Vec<_> = attrs.keys().cloned().collect();
    keys.sort();
    println!("RESULT S2.1 attribute keys: {keys:?}; persistence attribute = {:?}", attrs.get("persistence"));
    let listing = cmdkey_list();
    let relevant: Vec<String> = listing.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    println!("RESULT S2.2 cmdkey /list:AMS-SPIKE* output: {relevant:?}");
    // default persistence (no modifier)
    let d = Entry::new("svc-default", "AMS-SPIKE-u2").unwrap();
    d.set_password(&s).unwrap();
    println!("RESULT S2.3 persistence attribute with NO modifier: {:?}", d.get_attributes().unwrap().get("persistence"));
    // direct CredReadW to see the raw Persist value
    {
        use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
        use windows::core::PCWSTR;
        for (label, target) in [("Local modifier", "AMS-SPIKE-u1.svc"), ("default", "AMS-SPIKE-u2.svc-default")] {
            let w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
            let mut p: *mut CREDENTIALW = std::ptr::null_mut();
            let r = unsafe { CredReadW(PCWSTR(w.as_ptr()), CRED_TYPE_GENERIC, None, &mut p) };
            match r {
                Ok(()) => {
                    let persist = unsafe { (*p).Persist.0 };
                    let blob = unsafe { (*p).CredentialBlobSize };
                    println!("RESULT S2.4 CredReadW({label}): Persist = {persist} (1 session, 2 local machine, 3 enterprise), CredentialBlobSize = {blob} bytes for a {}-char ASCII value", s.len());
                    unsafe { CredFree(p.cast()) };
                }
                Err(er) => println!("RESULT S2.4 CredReadW({label}) failed: 0x{:08X}", er.code().0),
            }
        }
    }
    // S3 same-user read from a second process
    let mut ch = Command::new(env!("CARGO_BIN_EXE_credreader")).args(["cred", "svc", "AMS-SPIKE-u1"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    writeln!(ch.stdin.as_mut().unwrap(), "{s}").unwrap();
    let out = ch.wait_with_output().unwrap();
    println!("RESULT S3.1 second process of the same user reads the same target name: {}", String::from_utf8_lossy(&out.stdout).trim());
    // cleanup
    e.delete_credential().unwrap();
    d.delete_credential().unwrap();
    println!("RESULT S1.9 cleanup: cmdkey /list:AMS-SPIKE* after delete shows Target lines = {}", cmdkey_list().lines().any(|l| l.trim_start().starts_with("Target:")));
}

#[test]
fn s1_limits_collision_threads() {
    init();
    // size limit
    for len in [2560usize, 2561, 1280, 1281] {
        let v = "a".repeat(len);
        let e = Entry::new_with_modifiers("svc-size", "AMS-SPIKE-size", &local()).unwrap();
        let r = e.set_password(&v);
        let back = r.is_ok().then(|| e.get_password().map(|p| p == v));
        println!("RESULT S1.2 set_password with {len} ASCII bytes -> {:?} (mapped code {}); read back equal={:?}", r.as_ref().map(|_| "ok"), r.as_ref().err().map(err_code).unwrap_or_default(), back.map(|b| b.ok()));
        let _ = e.delete_credential();
    }
    // delimiter collision: user.service form
    let a = Entry::new_with_modifiers("y.z", "AMS-SPIKE-x", &local()).unwrap();
    let b = Entry::new_with_modifiers("z", "AMS-SPIKE-x.y", &local()).unwrap();
    a.set_password("first-value").unwrap();
    let got = b.get_password();
    println!("RESULT S1.3 service `y.z` + user `AMS-SPIKE-x` and service `z` + user `AMS-SPIKE-x.y` both map to target name `AMS-SPIKE-x.y.z`: second entry reads {:?} (collision confirmed={})", got.as_ref().map(|_| "first entry's value").map_err(err_code), got.is_ok());
    let _ = a.delete_credential();
    // two threads, one logical entry
    let iters = 100;
    let handles: Vec<_> = (0..2).map(|t| {
        std::thread::spawn(move || {
            let e = Entry::new_with_modifiers("svc-thr", "AMS-SPIKE-thr", &local()).unwrap();
            let mut errs: HashMap<String, u32> = HashMap::new();
            for i in 0..iters {
                if let Err(er) = e.set_password(&format!("v{t}-{i}")) {
                    *errs.entry(format!("set:{}", err_code(&er))).or_default() += 1;
                }
                if let Err(er) = e.get_password() {
                    *errs.entry(format!("get:{}", err_code(&er))).or_default() += 1;
                }
            }
            errs
        })
    }).collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    println!("RESULT S1.4 two threads x {iters} set+get on the same entry: errors per thread = {results:?}");
    let e = Entry::new_with_modifiers("svc-thr", "AMS-SPIKE-thr", &local()).unwrap();
    let _ = e.delete_credential();
    println!("RESULT S1.9 cleanup: leftover AMS-SPIKE Target lines = {}", cmdkey_list().lines().any(|l| l.trim_start().starts_with("Target:")));
}

#[test]
fn s4_dpapi() {
    let mut data = vec![0u8; 100 * 1024];
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for b in data.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = x as u8;
    }
    let ent = b"AMS-SPIKE-ENTROPY";
    let t0 = std::time::Instant::now();
    let blob = dpapi::protect(&data, ent).unwrap();
    let t_p = t0.elapsed();
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("blob.bin");
    std::fs::write(&f, &blob).unwrap();
    let t0 = std::time::Instant::now();
    let back = dpapi::unprotect(&std::fs::read(&f).unwrap(), ent).unwrap();
    println!("RESULT S4.1 100 KiB protected (blob {} bytes) in {t_p:?}, unprotected in {:?}; equal={}", blob.len(), t0.elapsed(), back == data);
    assert_eq!(back, data);
    let mut bad = blob.clone();
    let mid = bad.len() / 2;
    bad[mid] ^= 0x01;
    let r = dpapi::unprotect(&bad, ent);
    println!("RESULT S4.2a one byte flipped -> {:?}", r.as_ref().map(|_| "decrypted").map_err(|c| format!("0x{:08X}", *c as u32)));
    assert!(r.is_err());
    let r = dpapi::unprotect(&blob, b"wrong entropy");
    println!("RESULT S4.2b wrong entropy -> {:?}", r.as_ref().map(|_| "decrypted").map_err(|c| format!("0x{:08X}", *c as u32)));
    assert!(r.is_err());
    let digest = hex(&Sha256::digest(&data));
    let o = Command::new(env!("CARGO_BIN_EXE_credreader")).args(["dpapi"]).arg(&f).arg(&digest).output().unwrap();
    println!("RESULT S4.3 a second process of the same user unprotects the file: {}", String::from_utf8_lossy(&o.stdout).trim());
    println!("RESULT S4.4 flags=0 (not CRYPTPROTECT_LOCAL_MACHINE): the blob is bound to the current user's logon");
}

#[test]
fn s6_memory_after_drop() {
    use std::hint::black_box;
    const MASK: u8 = 0x5A;
    // A: sentinel from format! (capacity may exceed length) moved into a SecretString
    // B: plain String control
    // C: exact-capacity String moved into a SecretString (no reallocation on conversion)
    let a = sentinel();
    let b = sentinel();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut c = String::with_capacity(13 + id.len());
    c.push_str("AMS-SENTINEL-");
    c.push_str(&id);
    drop(id);
    println!("RESULT S6.0 String capacity vs length: A len={} cap={}; C len={} cap={}", a.len(), a.capacity(), c.len(), c.capacity());
    let (ma, mb, mc) = (mem::mask(a.as_bytes(), MASK), mem::mask(b.as_bytes(), MASK), mem::mask(c.as_bytes(), MASK));
    let sa = SecretString::from(a);
    let control: String = b;
    let sc = SecretString::from(c);
    let n = |m: &Vec<u8>| mem::count_masked(m, MASK);
    let alive = (n(&ma), n(&mb), n(&mc));
    black_box(sa.expose_secret().len());
    black_box(sc.expose_secret().len());
    black_box(control.len());
    let exposed = (n(&ma), n(&mb), n(&mc));
    drop(sa);
    drop(sc);
    let after_secret_drop = (n(&ma), n(&mb), n(&mc));
    drop(control);
    let after_all = (n(&ma), n(&mb), n(&mc));
    println!("RESULT S6.1 occurrences in this process's committed memory as (A: SecretString from a String with spare capacity / B: plain String control / C: SecretString from an exact-capacity String): both alive {alive:?}; after one expose_secret() {exposed:?}; after dropping the SecretStrings {after_secret_drop:?}; after dropping the plain String {after_all:?}");
    println!("RESULT S6.2 the scanner keeps each needle XOR-masked, so its own copy never matches; counts are exact byte matches over every committed readable region");
    assert_eq!(after_secret_drop.2, 0);
    assert_eq!(after_secret_drop.1, 1);
}
