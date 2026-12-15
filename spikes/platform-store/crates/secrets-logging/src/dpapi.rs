//! S4 DPAPI helpers over the `windows` crate.
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
}

fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { let _ = LocalFree(Some(HLOCAL(out.pbData.cast()))); }
    v
}

pub fn protect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, i32> {
    let input = blob(data);
    let ent = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptProtectData(&input, None, Some(&ent), None, None, 0, &mut out) }.map_err(|e| e.code().0)?;
    Ok(take(out))
}

pub fn unprotect(data: &[u8], entropy: &[u8]) -> Result<Vec<u8>, i32> {
    let input = blob(data);
    let ent = blob(entropy);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe { CryptUnprotectData(&input, None, Some(&ent), None, None, 0, &mut out) }.map_err(|e| e.code().0)?;
    Ok(take(out))
}
