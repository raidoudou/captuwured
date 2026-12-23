//! Named pipes of the current Windows user: every `unsafe` of the link.
//!
//! The pipes are overlapped: on a handle that is not, a write waits for the
//! read in progress, and a client is read all the time. Each call is given
//! the [`Signal`] that ends it early.

use std::ffi::c_void;
use std::io;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES,
    PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, ResetEvent, SetEvent,
    WaitForMultipleObjects,
};
use windows::core::{HSTRING, PWSTR};

/// Of each instance, each way. A longer write waits for its reader.
const BUFFER_BYTES: u32 = 64 * 1024;

/// A handle closed when dropped.
struct Owned(HANDLE);

// SAFETY: a kernel handle may be used from any thread.
unsafe impl Send for Owned {}
// SAFETY: as above; the kernel serializes what is done with it.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is owned, and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Stays set until [`clear`](Self::clear)ed.
pub struct Signal(Owned);

impl Signal {
    pub fn new() -> io::Result<Signal> {
        // SAFETY: no attributes, no name; the handle returned is owned here.
        Ok(Signal(Owned(unsafe {
            CreateEventW(None, true, false, None)
        }?)))
    }

    pub fn set(&self) {
        // SAFETY: an event of this process.
        let _ = unsafe { SetEvent(self.0.0) };
    }

    pub fn clear(&self) {
        // SAFETY: an event of this process.
        let _ = unsafe { ResetEvent(self.0.0) };
    }
}

/// The security descriptor of the pipes: the user who runs the app, alone.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn of_the_user() -> io::Result<Descriptor> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the string lives through the call; the descriptor it
        // allocates is freed on drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(user_only()?),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        Ok(Descriptor(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion with LocalAlloc.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// `D:P(A;;GA;;;<SID>)`: all for the user, nothing for the others.
fn user_only() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle of this process; `token` is owned below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    let token = Owned(token);
    let mut bytes = 0;
    // SAFETY: asks for the size only; it fails, by contract.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut bytes) };
    // `u64`: a TOKEN_USER holds a pointer, its buffer is aligned for one.
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8).max(1)];
    // SAFETY: the buffer holds `bytes` bytes or more.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            bytes,
            &mut bytes,
        )
    }?;
    // SAFETY: filled by the call above, aligned; the SID it points to is in
    // the buffer, which outlives its use.
    let sid = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() }.User.Sid;
    let mut text = PWSTR::null();
    // SAFETY: a valid SID; the string is freed right after its copy.
    let sid = unsafe {
        ConvertSidToStringSidW(sid, &mut text)?;
        let copy = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        copy
    }
    .map_err(io::Error::other)?;
    Ok(format!("D:P(A;;GA;;;{sid})"))
}

/// One instance of a pipe: one client at a time.
pub struct Pipe(Owned);

impl Pipe {
    /// All the instances of the pipe `name`, `count` of them. An error if
    /// another program has the name.
    pub fn instances(name: &str, count: u32) -> io::Result<Vec<Pipe>> {
        let descriptor = Descriptor::of_the_user()?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0.0,
            bInheritHandle: false.into(),
        };
        (0..count)
            .map(|i| {
                let first = if i == 0 {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    FILE_FLAGS_AND_ATTRIBUTES(0)
                };
                // SAFETY: the name and the descriptor live through the call.
                let handle = unsafe {
                    CreateNamedPipeW(
                        &HSTRING::from(name),
                        PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
                        PIPE_TYPE_BYTE
                            | PIPE_READMODE_BYTE
                            | PIPE_WAIT
                            | PIPE_REJECT_REMOTE_CLIENTS,
                        count,
                        BUFFER_BYTES,
                        BUFFER_BYTES,
                        0,
                        Some(&security),
                    )
                };
                if handle.is_invalid() {
                    return Err(io::Error::last_os_error());
                }
                Ok(Pipe(Owned(handle)))
            })
            .collect()
    }

    /// Waits for a client; `false` when `cut` came first.
    pub fn connect(&self, cut: &Signal) -> io::Result<bool> {
        let done = self.overlapped(cut, |overlapped| {
            // SAFETY: `overlapped` lives until the operation ends.
            match unsafe { ConnectNamedPipe(self.0.0, Some(overlapped)) } {
                // It came between two calls: nothing is pending.
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(Some(0)),
                other => other.map(|()| None),
            }
        })?;
        Ok(done.is_some())
    }

    /// Reads what there is, waiting for a byte at least; 0 when `cut` came
    /// first. The client gone is an error.
    pub fn read(&self, buffer: &mut [u8], cut: &Signal) -> io::Result<usize> {
        let done = self.overlapped(cut, |overlapped| {
            // SAFETY: the buffer and `overlapped` live until the operation
            // ends, which `overlapped()` waits for.
            unsafe { ReadFile(self.0.0, Some(&mut *buffer), None, Some(overlapped)) }.map(|()| None)
        })?;
        Ok(done.unwrap_or(0) as usize)
    }

    /// Writes all of `bytes`, waiting for the client to read them; an error
    /// when `cut` came first.
    pub fn write_all(&self, mut bytes: &[u8], cut: &Signal) -> io::Result<()> {
        while !bytes.is_empty() {
            let done = self.overlapped(cut, |overlapped| {
                // SAFETY: as in `read`.
                unsafe { WriteFile(self.0.0, Some(bytes), None, Some(overlapped)) }.map(|()| None)
            })?;
            match done {
                Some(written) if written > 0 => bytes = &bytes[written as usize..],
                _ => return Err(io::ErrorKind::Interrupted.into()),
            }
        }
        Ok(())
    }

    /// Lets the client go: the instance can take another one.
    pub fn disconnect(&self) {
        // SAFETY: a pipe of this process, with no operation in progress.
        let _ = unsafe { DisconnectNamedPipe(self.0.0) };
    }

    /// Runs one overlapped operation to its end: the bytes moved, or `None`
    /// when `cut` came first (the operation is then cancelled, and over).
    /// `start` gives `Some(bytes)` when nothing was left pending.
    fn overlapped(
        &self,
        cut: &Signal,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<Option<u32>>,
    ) -> io::Result<Option<u32>> {
        let finished = Signal::new()?;
        let mut overlapped = OVERLAPPED {
            hEvent: finished.0.0,
            ..OVERLAPPED::default()
        };
        let state: *mut OVERLAPPED = &mut overlapped;
        match start(state) {
            Ok(Some(bytes)) => return Ok(Some(bytes)),
            Ok(None) => {}
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
            Err(e) => return Err(e.into()),
        }
        // `cut` first: it wins over an operation that ends at once each time.
        // SAFETY: two events alive through the wait.
        let woken = unsafe { WaitForMultipleObjects(&[cut.0.0, finished.0.0], false, INFINITE) };
        let was_cut = woken == WAIT_OBJECT_0;
        if was_cut {
            // SAFETY: the operation of `state` on this handle, or none left.
            let _ = unsafe { CancelIoEx(self.0.0, Some(state)) };
        }
        let mut bytes = 0;
        // Waits for the end, cancelled or not: until then the kernel writes
        // in `overlapped` and in the buffer.
        // SAFETY: the operation started above, whose state is alive.
        let ended = unsafe { GetOverlappedResult(self.0.0, state, &mut bytes, true) };
        if was_cut {
            return Ok(None);
        }
        ended?;
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_user_is_let_in() {
        let sddl = user_only().unwrap();
        assert!(sddl.starts_with("D:P(A;;GA;;;S-1-5-"), "{sddl}");
        assert_eq!(sddl.matches("(A;").count(), 1);
        Descriptor::of_the_user().unwrap();
    }
}
