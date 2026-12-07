//! Which program a process or a window is: its exe's path and the name in its version info. An
//! adapter several features use (the player, the load notices, the replay's clip names).

use std::ffi::c_void;
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    core::{HSTRING, PWSTR},
};

/// The exe's full path; `None` for a process this user may not look into.
pub fn path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// The "File description" of the exe ("Google Chrome"); `None` when it has none.
pub fn description(exe: &str) -> Option<String> {
    let path = HSTRING::from(exe);
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let query = |key: &str| -> Option<(*const c_void, u32)> {
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                &HSTRING::from(key),
                &mut ptr,
                &mut len,
            )
        }
        .as_bool()
        .then_some((ptr.cast_const(), len))
    };
    // The first language the file has: pairs of u16, language and code page.
    let (ptr, len) = query("\\VarFileInfo\\Translation")?;
    if len < 4 {
        return None;
    }
    // SAFETY: VerQueryValueW points into `data` at `len` valid bytes, at least two u16 here.
    let (lang, page) = unsafe {
        let words = ptr.cast::<u16>();
        (*words, *words.add(1))
    };
    let (ptr, len) = query(&format!(
        "\\StringFileInfo\\{lang:04x}{page:04x}\\FileDescription"
    ))?;
    // SAFETY: a string value: `len` UTF-16 units including the trailing zero, inside `data`.
    let text = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize) };
    let name = String::from_utf16_lossy(text)
        .trim_end_matches('\0')
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}
