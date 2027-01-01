use std::{io, path::PathBuf};

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::c_void,
        os::windows::ffi::{OsStrExt, OsStringExt},
        ptr,
    };

    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[repr(C)]
    struct DropFiles {
        offset: u32,
        x: i32,
        y: i32,
        non_client: i32,
        wide: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, data: isize) -> isize;
        fn GetClipboardData(format: u32) -> isize;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(memory: isize) -> *mut c_void;
        fn GlobalUnlock(memory: isize) -> i32;
        fn GlobalFree(memory: isize) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(drop: isize, index: u32, path: *mut u16, chars: u32) -> u32;
    }

    fn last_error() -> io::Error {
        io::Error::last_os_error()
    }

    pub fn set_files(paths: &[PathBuf]) -> io::Result<()> {
        let mut names: Vec<u16> = Vec::new();
        for path in paths {
            names.extend(path.as_os_str().encode_wide());
            names.push(0);
        }
        names.push(0);
        let bytes = std::mem::size_of::<DropFiles>() + names.len() * std::mem::size_of::<u16>();
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
        if memory == 0 {
            return Err(last_error());
        }
        let data = unsafe { GlobalLock(memory) };
        if data.is_null() {
            unsafe { GlobalFree(memory) };
            return Err(last_error());
        }
        unsafe {
            ptr::write(
                data.cast::<DropFiles>(),
                DropFiles {
                    offset: std::mem::size_of::<DropFiles>() as u32,
                    x: 0,
                    y: 0,
                    non_client: 0,
                    wide: 1,
                },
            );
            ptr::copy_nonoverlapping(
                names.as_ptr(),
                data.cast::<u8>()
                    .add(std::mem::size_of::<DropFiles>())
                    .cast::<u16>(),
                names.len(),
            );
            GlobalUnlock(memory);
        }
        if unsafe { OpenClipboard(0) } == 0 {
            unsafe { GlobalFree(memory) };
            return Err(last_error());
        }
        let result = unsafe {
            if EmptyClipboard() == 0 || SetClipboardData(CF_HDROP, memory) == 0 {
                Err(last_error())
            } else {
                Ok(())
            }
        };
        unsafe {
            CloseClipboard();
            if result.is_err() {
                GlobalFree(memory);
            }
        }
        result
    }

    pub fn get_files() -> io::Result<Vec<PathBuf>> {
        if unsafe { IsClipboardFormatAvailable(CF_HDROP) } == 0 {
            return Ok(Vec::new());
        }
        if unsafe { OpenClipboard(0) } == 0 {
            return Err(last_error());
        }
        let result = (|| -> io::Result<Vec<PathBuf>> {
            unsafe {
                let drop = GetClipboardData(CF_HDROP);
                if drop == 0 {
                    return Err(last_error());
                }
                let count = DragQueryFileW(drop, u32::MAX, ptr::null_mut(), 0);
                let mut paths = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let len = DragQueryFileW(drop, i, ptr::null_mut(), 0);
                    let mut wide = vec![0u16; len as usize + 1];
                    let read = DragQueryFileW(drop, i, wide.as_mut_ptr(), wide.len() as u32);
                    if read == 0 {
                        return Err(last_error());
                    }
                    wide.truncate(read as usize);
                    paths.push(PathBuf::from(std::ffi::OsString::from_wide(&wide)));
                }
                Ok(paths)
            }
        })();
        unsafe { CloseClipboard() };
        result
    }
}

#[cfg(windows)]
pub use windows::{get_files, set_files};

#[cfg(not(windows))]
pub fn set_files(_: &[PathBuf]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "file clipboard is only available on Windows",
    ))
}

#[cfg(not(windows))]
pub fn get_files() -> io::Result<Vec<PathBuf>> {
    Ok(Vec::new())
}
