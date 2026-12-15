//! credreader: second process of the same user (S3, S4c).
//!   credreader cred <service> <user>      value expected on stdin (one line)
//!   credreader dpapi <file> <sha256-hex>  unprotect with the fixed entropy and compare the digest
use std::io::BufRead;

use sha2::{Digest, Sha256};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "cred" => {
            let mut expected = String::new();
            std::io::stdin().lock().read_line(&mut expected).unwrap();
            let expected = expected.trim().to_string();
            keyring_core::set_default_store(windows_native_keyring_store::Store::new().unwrap());
            let e = keyring_core::Entry::new(&a[2], &a[3]).unwrap();
            match e.get_password() {
                Ok(p) if p == expected => println!("MATCH"),
                Ok(_) => println!("MISMATCH"),
                Err(err) => println!("ERR:{err:?}"),
            }
        }
        "dpapi" => {
            let data = std::fs::read(&a[2]).unwrap();
            match secrets_logging::dpapi::unprotect(&data, b"AMS-SPIKE-ENTROPY") {
                Ok(p) => {
                    let h: String = Sha256::digest(&p).iter().map(|b| format!("{b:02x}")).collect();
                    println!("{}", if h == a[3] { "MATCH" } else { "MISMATCH" });
                }
                Err(c) => println!("ERR:0x{c:08X}"),
            }
        }
        _ => unreachable!(),
    }
}
