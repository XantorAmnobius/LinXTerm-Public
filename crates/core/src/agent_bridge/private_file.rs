//! Attachment descriptors are local capabilities, never session metadata.
use std::{
    io::{Read, Write},
    path::Path,
};
use zeroize::Zeroizing;
const LOCK_HELD: &str =
    "Agent access is owned by another LinXTerm instance. Use that instance or close it first.";
/// For a lease held only for a moment. Starting a terminal on another thread can hold a copy of a
/// locked file for the instant between fork and exec, which is not another LinXTerm instance.
pub(super) fn lock_briefly(path: &Path) -> Result<std::fs::File, String> {
    let mut attempts = 0;
    loop {
        match lock(path) {
            Err(error) if error == LOCK_HELD && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            result => return result,
        }
    }
}
pub(super) fn lock(path: &Path) -> Result<std::fs::File, String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let before = std::fs::symlink_metadata(path)
                .map_err(|_| "Cannot inspect the agent ownership file.")?;
            if !before.is_file() || before.file_type().is_symlink() {
                return Err("Invalid agent ownership file.".into());
            }
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .map_err(|_| "Cannot open the agent ownership file.")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::{MetadataExt, PermissionsExt};
                unsafe extern "C" {
                    fn getuid() -> u32;
                }
                let after = file
                    .metadata()
                    .map_err(|_| "Cannot inspect the opened ownership file.")?;
                if before.dev() != after.dev()
                    || before.ino() != after.ino()
                    || after.uid() != unsafe { getuid() }
                    || after.permissions().mode() & 0o077 != 0
                {
                    return Err("Agent ownership needs this user's private file.".into());
                }
            }
            file
        }
        Err(_) => return Err("Cannot create the agent ownership file.".into()),
    };
    file.try_lock().map_err(|_| LOCK_HELD)?;
    Ok(file)
}
pub(super) fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "Cannot generate private file identity.")?;
    let temporary = path.with_extension(format!(
        "new-{}",
        nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    write(&temporary, bytes)?;
    let result = std::fs::rename(&temporary, path)
        .map_err(|_| "Cannot atomically publish the agent settings/endpoint.".into());
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
pub(super) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let protected = protect(bytes)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|_| "Cannot create the private GUI attachment file.".to_string())?;
    let result = file
        .write_all(&protected)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Cannot save the private GUI attachment file.");
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result.map_err(str::to_owned)
}
pub(super) fn read(path: &Path) -> Result<Zeroizing<Vec<u8>>, String> {
    if !path.is_absolute() {
        return Err("GUI attachment path must be absolute.".into());
    }
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| "GUI attachment file is unavailable; enable access in the GUI.")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 8192 {
        return Err("Invalid GUI attachment file.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        unsafe extern "C" {
            fn getuid() -> u32;
        }
        if metadata.permissions().mode() & 0o077 != 0 || metadata.uid() != unsafe { getuid() } {
            return Err(
                "GUI attachment must be owned by this user with private (0600) permissions.".into(),
            );
        }
    }
    let file = std::fs::File::open(path).map_err(|_| "Cannot read GUI attachment file.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let opened = file
            .metadata()
            .map_err(|_| "Cannot inspect GUI attachment file.")?;
        if !opened.is_file()
            || opened.dev() != metadata.dev()
            || opened.ino() != metadata.ino()
            || opened.uid() != metadata.uid()
            || opened.permissions().mode() & 0o077 != 0
        {
            return Err("GUI attachment changed while opening it.".into());
        }
    }
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(8193)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read GUI attachment file.")?;
    if bytes.len() > 8192 {
        return Err("GUI attachment exceeds its limit.".into());
    }
    unprotect(&bytes)
}
#[cfg(not(windows))]
fn protect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    Ok(Zeroizing::new(bytes.to_vec()))
}
#[cfg(not(windows))]
fn unprotect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    protect(bytes)
}
#[cfg(windows)]
fn protect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    dpapi(bytes, true)
}
#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    dpapi(bytes, false)
}

#[cfg(windows)]
fn dpapi(bytes: &[u8], encrypt: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    use std::{ffi::c_void, ptr};
    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *mut Blob,
            description: *const u16,
            entropy: *mut Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *mut Blob,
            description: *mut *mut u16,
            entropy: *mut Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }
    let mut input = Blob {
        len: bytes
            .len()
            .try_into()
            .map_err(|_| "Attachment exceeds its limit.")?,
        data: bytes.as_ptr() as *mut u8,
    };
    let mut output = Blob {
        len: 0,
        data: ptr::null_mut(),
    };
    // Current-user protection, no machine-wide flag; forbidden UI on both calls.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &mut input,
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &mut input,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err("Cannot protect/unprotect GUI attachment for this Windows user.".into());
    }
    let result = if output.data.is_null() || output.len > 8192 {
        Err("Invalid protected GUI attachment.".into())
    } else {
        Ok(Zeroizing::new(
            unsafe { std::slice::from_raw_parts(output.data, output.len as usize) }.to_vec(),
        ))
    };
    if !output.data.is_null() {
        // Erase the unmanaged plaintext before returning memory to the OS.
        if !encrypt {
            use zeroize::Zeroize;
            unsafe { std::slice::from_raw_parts_mut(output.data, output.len as usize) }.zeroize();
        }
        unsafe {
            LocalFree(output.data.cast());
        }
    }
    result
}
