//! Single instance (AMS-D69): a per-user named mutex decides who is the primary
//! process; a per-user named pipe carries the second start's arguments to the primary.
//! Windows only.
//!
//! Names are `Local\AgentMindStudio.<key>.<hash of user SID>` (mutex) and
//! `\\.\pipe\AgentMindStudio.<key>.<hash of user SID>` (pipe). `Local\` is per logon session, so
//! the same user in two sessions (for example a second remote session) gets one instance each.
//! The pipe refuses remote clients and is limited by an SDDL string to the current user's SID.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, PWSTR};

/// Largest forwarded message (the argument list of a second start).
pub const MAX_MESSAGE: usize = 64 * 1024;

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The SID of the current user as a string, for example `S-1-5-21-...`.
pub fn current_user_sid() -> io::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(io::Error::other)?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let r = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut _),
            len,
            &mut len,
        );
        let _ = CloseHandle(token);
        r.map_err(io::Error::other)?;
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(tu.User.Sid, &mut s).map_err(io::Error::other)?;
        let out = s.to_string().map_err(io::Error::other);
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut _)));
        out
    }
}

/// The two object names for one application key and the current user.
#[derive(Debug, Clone)]
pub struct InstanceNames {
    pub mutex: String,
    pub pipe: String,
    sid: String,
}

impl InstanceNames {
    pub fn for_current_user(app_key: &str) -> io::Result<Self> {
        let sid = current_user_sid()?;
        let h = Sha256::digest(sid.as_bytes());
        let tag: String = h.iter().take(8).map(|b| format!("{b:02x}")).collect();
        Ok(InstanceNames {
            mutex: format!("Local\\AgentMindStudio.{app_key}.{tag}"),
            pipe: format!("\\\\.\\pipe\\AgentMindStudio.{app_key}.{tag}"),
            sid,
        })
    }
}

/// Owns the named mutex. Dropping it (or the process ending, however it ends) releases the name.
#[derive(Debug)]
pub struct Primary {
    mutex: HANDLE,
    pub names: InstanceNames,
}

impl Drop for Primary {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.mutex);
        }
    }
}

#[derive(Debug)]
pub enum Role {
    Primary(Primary),
    Secondary,
}

/// Creates or opens the per-user named mutex. The first caller is `Primary`; the others are `Secondary`.
pub fn acquire(names: &InstanceNames) -> io::Result<Role> {
    unsafe {
        let name = wide(&names.mutex);
        let h = CreateMutexW(None, false, PCWSTR(name.as_ptr())).map_err(io::Error::other)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            Ok(Role::Secondary)
        } else {
            Ok(Role::Primary(Primary {
                mutex: h,
                names: names.clone(),
            }))
        }
    }
}

/// The pipe server of the primary. Each accepted client sends one message; the handler gets the
/// argument list and the server answers `OK`. Dropping the server stops the thread.
#[derive(Debug)]
pub struct PipeServer {
    stop: Arc<AtomicBool>,
    pipe_name: String,
    thread: Option<JoinHandle<()>>,
}

struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}

pub fn serve<F>(names: &InstanceNames, mut handler: F) -> io::Result<PipeServer>
where
    F: FnMut(Vec<String>) + Send + 'static,
{
    let sddl = wide(&format!("D:(A;;GA;;;{})", names.sid));
    let pipe_w = wide(&names.pipe);
    let handle = unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(io::Error::other)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let h = CreateNamedPipeW(
            PCWSTR(pipe_w.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            MAX_MESSAGE as u32,
            MAX_MESSAGE as u32,
            0,
            Some(&sa),
        );
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        h
    };
    if handle.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let sh = SendHandle(handle);
    let thread = thread::spawn(move || {
        let sh = sh;
        let h = sh.0;
        loop {
            let connected = unsafe { ConnectNamedPipe(h, None) };
            // ERROR_PIPE_CONNECTED (a client connected between create and connect) also counts.
            let ok = connected.is_ok() || unsafe { GetLastError() }.0 == 535;
            if stop2.load(Ordering::SeqCst) {
                break;
            }
            if ok {
                // Borrow the handle as a File without closing it.
                let mut f =
                    std::mem::ManuallyDrop::new(unsafe { File::from_raw_handle(h.0 as RawHandle) });
                if let Ok(args) = read_message(&mut f) {
                    handler(args);
                    let _ = f.write_all(b"OK");
                    let _ = f.flush();
                }
            }
            unsafe {
                // Wait until the client has read the answer: a disconnect discards unread data.
                let _ = FlushFileBuffers(h);
                let _ = DisconnectNamedPipe(h);
            }
        }
        unsafe {
            let _ = CloseHandle(h);
        }
    });
    Ok(PipeServer {
        stop,
        pipe_name: names.pipe.clone(),
        thread: Some(thread),
    })
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn read_message(f: &mut File) -> io::Result<Vec<String>> {
    let mut len = [0u8; 4];
    f.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_MESSAGE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut buf = vec![0u8; n];
    f.read_exact(&mut buf)?;
    let s = String::from_utf8(buf)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not utf-8"))?;
    Ok(if s.is_empty() {
        Vec::new()
    } else {
        s.split('\0').map(String::from).collect()
    })
}

/// Why a forward failed.
#[derive(Debug)]
pub enum ForwardError {
    /// The pipe did not appear within the time limit (the primary holds the mutex but does not serve).
    NoPipe(Duration),
    TooLarge,
    Io(io::Error),
    /// The primary did not answer `OK` within the time limit.
    NoAck,
}

/// The second start: connect to the primary's pipe (retrying while it is being created or busy),
/// send the arguments and wait for `OK`, all within `limit`.
pub fn forward(
    names: &InstanceNames,
    args: &[String],
    limit: Duration,
) -> Result<Duration, ForwardError> {
    let msg = args.join("\0");
    if msg.len() > MAX_MESSAGE {
        return Err(ForwardError::TooLarge);
    }
    let start = Instant::now();
    let mut f = loop {
        // 231 = ERROR_PIPE_BUSY, 2 = ERROR_FILE_NOT_FOUND: retry both until the limit.
        match OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(0)
            .open(&names.pipe)
        {
            Ok(f) => break f,
            Err(e) if matches!(e.raw_os_error(), Some(231) | Some(2)) => {
                if start.elapsed() >= limit {
                    return Err(ForwardError::NoPipe(start.elapsed()));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(ForwardError::Io(e)),
        }
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let payload = [(msg.len() as u32).to_le_bytes().to_vec(), msg.into_bytes()].concat();
    thread::spawn(move || {
        let r = (|| -> io::Result<[u8; 2]> {
            f.write_all(&payload)?;
            f.flush()?;
            let mut ack = [0u8; 2];
            f.read_exact(&mut ack)?;
            Ok(ack)
        })();
        let _ = tx.send(r);
    });
    match rx.recv_timeout(
        limit
            .saturating_sub(start.elapsed())
            .max(Duration::from_millis(50)),
    ) {
        Ok(Ok(a)) if &a == b"OK" => Ok(start.elapsed()),
        Ok(Ok(_)) | Ok(Err(_)) => Err(ForwardError::NoAck),
        Err(_) => Err(ForwardError::NoAck),
    }
}
