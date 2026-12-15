//! S6 helper: count occurrences of a needle in this process's own committed memory.
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::GetCurrentProcessId;

/// The needle is passed XOR-masked so that its plain bytes never exist in the scanner's own data.
pub fn count_masked(masked: &[u8], mask: u8) -> usize {
    let _ = unsafe { GetCurrentProcessId() };
    let mut count = 0usize;
    let mut addr = 0usize;
    let readable = PAGE_READONLY.0 | PAGE_READWRITE.0 | PAGE_WRITECOPY.0 | PAGE_EXECUTE_READ.0 | PAGE_EXECUTE_READWRITE.0 | PAGE_EXECUTE_WRITECOPY.0;
    loop {
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let n = unsafe { VirtualQuery(Some(addr as *const _), &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        if n == 0 {
            break;
        }
        let base = mbi.BaseAddress as usize;
        let size = mbi.RegionSize;
        if mbi.State == MEM_COMMIT && (mbi.Protect.0 & readable) != 0 && (mbi.Protect.0 & (PAGE_GUARD.0 | PAGE_NOACCESS.0)) == 0 {
            let hay = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
            let first = masked[0] ^ mask;
            let mut i = 0;
            while i + masked.len() <= hay.len() {
                if hay[i] == first && masked.iter().enumerate().all(|(k, m)| hay[i + k] == (m ^ mask)) {
                    // do not count the masked needle itself (it is stored masked, so it cannot match)
                    count += 1;
                    i += masked.len();
                } else {
                    i += 1;
                }
            }
        }
        addr = base + size;
        if addr == 0 {
            break;
        }
    }
    count
}

pub fn mask(needle: &[u8], m: u8) -> Vec<u8> {
    needle.iter().map(|b| b ^ m).collect()
}
