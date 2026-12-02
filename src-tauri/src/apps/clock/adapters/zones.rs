//! Windows' time zones: the list (`EnumDynamicTimeZoneInformation`), each zone's display name
//! in the language of Windows (`MUI_Display` in the registry, read through the zone resource
//! DLL), and a zone's offset at a moment, summer time included.

use super::super::zones::{Zone, Zones};
use crate::fault::Failed;
use windows::{
    Win32::{
        Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, FILETIME, SYSTEMTIME},
        System::{
            Registry::{
                HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_MUI_STRING_TRUNCATE, RRF_RT_REG_SZ,
                RegCloseKey, RegGetValueW, RegLoadMUIStringW, RegOpenKeyExW,
            },
            Time::{
                DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation,
                FileTimeToSystemTime, GetDynamicTimeZoneInformation, SystemTimeToFileTime,
                SystemTimeToTzSpecificLocalTimeEx, TIME_ZONE_ID_INVALID,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

const ZONES_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\";

pub struct WindowsZones;

fn key_name(info: &DYNAMIC_TIME_ZONE_INFORMATION) -> String {
    let raw = &info.TimeZoneKeyName;
    let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..len])
}

fn all() -> Result<Vec<DYNAMIC_TIME_ZONE_INFORMATION>, Failed> {
    let mut out = Vec::new();
    for index in 0.. {
        let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
        let code = unsafe { EnumDynamicTimeZoneInformation(index, &mut info) };
        if code == ERROR_NO_MORE_ITEMS.0 {
            break;
        }
        if code != ERROR_SUCCESS.0 {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::WIN32_ERROR(code).to_hresult(),
            )
            .into());
        }
        out.push(info);
    }
    Ok(out)
}

/// The localized name first; the plain `Display` (the language Windows was installed in) if
/// the resource can't be read.
fn display(key: &str) -> Option<String> {
    let path = HSTRING::from(format!("{ZONES_KEY}{key}"));
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &path, None, KEY_READ, &mut hkey) == ERROR_SUCCESS {
            let mut buf = [0u16; 256];
            let mut size = 0u32;
            let read = RegLoadMUIStringW(
                hkey,
                &HSTRING::from("MUI_Display"),
                Some(PWSTR(buf.as_mut_ptr())),
                (buf.len() * 2) as u32,
                Some(&mut size),
                REG_MUI_STRING_TRUNCATE,
                PCWSTR::null(),
            );
            let _ = RegCloseKey(hkey);
            if read == ERROR_SUCCESS {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                return Some(String::from_utf16_lossy(&buf[..len]));
            }
        }
        let mut buf = [0u16; 256];
        let mut size = (buf.len() * 2) as u32;
        let read = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &path,
            &HSTRING::from("Display"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        );
        (read == ERROR_SUCCESS).then(|| {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..len])
        })
    }
}

fn system_time(unix_ms: u64) -> SYSTEMTIME {
    // FILETIME counts 100 ns from 1601, Unix time ms from 1970.
    let ticks = unix_ms * 10_000 + 116_444_736_000_000_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut out = SYSTEMTIME::default();
    unsafe {
        let _ = FileTimeToSystemTime(&file, &mut out);
    }
    out
}

fn unix(time: &SYSTEMTIME) -> Result<i64, Failed> {
    let mut file = FILETIME::default();
    unsafe { SystemTimeToFileTime(time, &mut file)? };
    let ticks = (u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime);
    Ok((ticks as i64 - 116_444_736_000_000_000) / 10_000)
}

impl Zones for WindowsZones {
    fn list(&self) -> Result<Vec<Zone>, Failed> {
        Ok(all()?
            .iter()
            .map(|info| {
                let key = key_name(info);
                let display = display(&key).unwrap_or_else(|| key.clone());
                Zone { key, display }
            })
            .collect())
    }

    fn offset(&self, key: &str, unix_ms: u64) -> Result<i64, Failed> {
        let zones = all()?;
        let Some(info) = zones.iter().find(|z| key_name(z) == key) else {
            return Err(Failed::because(
                crate::fault::Cause::Missing,
                windows::core::Error::from_hresult(windows::core::HRESULT(0x8007_0002u32 as i32)),
            ));
        };
        let utc = system_time(unix_ms - unix_ms % 1000);
        let mut local = SYSTEMTIME::default();
        unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(info), &utc, &mut local)? };
        let diff = unix(&local)? - (unix_ms - unix_ms % 1000) as i64;
        // Whole minutes: every zone is.
        Ok((diff as f64 / 60_000.0).round() as i64 * 60_000)
    }

    fn here(&self) -> Result<String, Failed> {
        let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
        if unsafe { GetDynamicTimeZoneInformation(&mut info) } == TIME_ZONE_ID_INVALID {
            return Err(windows::core::Error::from_thread().into());
        }
        Ok(key_name(&info))
    }
}
