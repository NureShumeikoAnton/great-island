//! Every process's processor time for the load notices (EnumProcesses, GetProcessTimes and
//! the exe path); an app's name is `crate::program`.

use crate::{fault::Failed, notify::usage};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::{
            ProcessStatus::EnumProcesses,
            SystemInformation::{GetSystemInfo, GetSystemTimeAsFileTime, SYSTEM_INFO},
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::PWSTR,
};

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn pids() -> Result<Vec<u32>, Failed> {
    let mut pids = vec![0u32; 1024];
    loop {
        let size = (pids.len() * 4) as u32;
        let mut used = 0u32;
        unsafe { EnumProcesses(pids.as_mut_ptr(), size, &mut used)? };
        // A full buffer may have cut the list short.
        if used < size {
            pids.truncate(used as usize / 4);
            return Ok(pids);
        }
        pids.resize(pids.len() * 2, 0);
    }
}

/// A process this user may not look into (a protected system one) is left out.
fn process(pid: u32) -> Option<usage::Process> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    let timed = unsafe { GetProcessTimes(handle, created, exited, kernel, user) }.is_ok();
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let named = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(handle);
    }
    (timed && named).then(|| usage::Process {
        pid,
        exe: String::from_utf16_lossy(&path[..len as usize]),
        cpu: ticks(times[2]) + ticks(times[3]),
    })
}

pub fn snapshot() -> Result<usage::Snapshot, Failed> {
    let processes = pids()?
        .into_iter()
        .filter(|&pid| pid != 0)
        .filter_map(process)
        .collect();
    let mut info = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut info) };
    Ok(usage::Snapshot {
        at: ticks(unsafe { GetSystemTimeAsFileTime() }),
        cores: info.dwNumberOfProcessors,
        processes,
    })
}

/// For an exe without a description: its file name without ".exe".
pub fn file_stem(exe: &str) -> String {
    Path::new(exe)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| exe.to_string())
}
