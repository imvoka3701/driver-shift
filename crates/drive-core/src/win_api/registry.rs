//! Safe Windows `HKEY_CURRENT_USER` (HKCU) Registry helpers running strictly under `asInvoker`.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD,
    REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};

use crate::error::{DriveShiftError, Result};
use crate::win_api::to_wide_null;

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Checks whether a subkey exists under `HKEY_CURRENT_USER`.
pub fn hkcu_key_exists(subkey: &str) -> bool {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status == ERROR_SUCCESS {
        let _guard = RegKeyGuard(hkey);
        true
    } else {
        false
    }
}

/// Reads a string (`REG_SZ` / `REG_EXPAND_SZ`) value from `HKEY_CURRENT_USER\<subkey>`.
pub fn read_hkcu_string(subkey: &str, value_name: Option<&str>) -> Option<String> {
    read_hive_string(HKEY_CURRENT_USER, subkey, value_name)
}

/// Reads a string (`REG_SZ` / `REG_EXPAND_SZ`) value from `HKEY_LOCAL_MACHINE\<subkey>` (read-only `asInvoker`).
pub fn read_hklm_string(subkey: &str, value_name: Option<&str>) -> Option<String> {
    read_hive_string(HKEY_LOCAL_MACHINE, subkey, value_name)
}

fn read_hive_string(hive: HKEY, subkey: &str, value_name: Option<&str>) -> Option<String> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = value_name.map(to_wide_null);
    let val_ptr = wide_val
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR::from_raw(v.as_ptr()));

    let mut reg_type = REG_VALUE_TYPE(0);
    let mut byte_len: u32 = 0;

    let query_size = unsafe {
        RegQueryValueExW(hkey, val_ptr, None, Some(&mut reg_type), None, Some(&mut byte_len))
    };
    if query_size != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }

    let mut buf = vec![0u8; byte_len as usize];
    let query_data = unsafe {
        RegQueryValueExW(
            hkey,
            val_ptr,
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if query_data != ERROR_SUCCESS {
        return None;
    }

    // Interpret UTF-16LE bytes and strip trailing nulls.
    let wide_slice: Vec<u16> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let trimmed_len = wide_slice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(wide_slice.len());
    Some(
        OsString::from_wide(&wide_slice[..trimmed_len])
            .to_string_lossy()
            .into_owned(),
    )
}

/// Enumerates direct child subkey names under `HKEY_CURRENT_USER\<subkey>`.
pub fn enum_hkcu_subkeys(subkey: &str) -> Vec<String> {
    enum_hive_subkeys(HKEY_CURRENT_USER, subkey)
}

/// Enumerates direct child subkey names under `HKEY_LOCAL_MACHINE\<subkey>` (read-only `asInvoker`).
pub fn enum_hklm_subkeys(subkey: &str) -> Vec<String> {
    enum_hive_subkeys(HKEY_LOCAL_MACHINE, subkey)
}

fn enum_hive_subkeys(hive: HKEY, subkey: &str) -> Vec<String> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_ENUMERATE_SUB_KEYS | KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let _guard = RegKeyGuard(hkey);

    let mut out = Vec::new();
    let mut index: u32 = 0;
    let mut name_buf = [0u16; 512];

    loop {
        let mut name_len = name_buf.len() as u32;
        let res = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                windows::core::PWSTR::from_raw(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                windows::core::PWSTR::null(),
                None,
                None,
            )
        };
        if res == ERROR_NO_MORE_ITEMS {
            break;
        }
        if res == ERROR_SUCCESS || res == ERROR_MORE_DATA {
            let s = OsString::from_wide(&name_buf[..name_len as usize])
                .to_string_lossy()
                .into_owned();
            out.push(s);
            index += 1;
        } else {
            break;
        }
    }
    out
}

/// Creates (or opens) `HKEY_CURRENT_USER\<subkey>` and writes a `REG_SZ` string value.
pub fn write_hkcu_string(subkey: &str, value_name: Option<&str>, value: &str) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let create_res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegCreateKeyExW".into(),
            code: create_res.0,
            message: format!("Không thể tạo khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = value_name.map(to_wide_null);
    let val_ptr = wide_val
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR::from_raw(v.as_ptr()));
    let wide_data = to_wide_null(value);
    let bytes: &[u8] = unsafe {
        std::slice::from_raw_parts(
            wide_data.as_ptr() as *const u8,
            wide_data.len() * std::mem::size_of::<u16>(),
        )
    };

    let set_res = unsafe { RegSetValueExW(hkey, val_ptr, 0, REG_SZ, Some(bytes)) };
    if set_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegSetValueExW".into(),
            code: set_res.0,
            message: format!("Không thể ghi giá trị Registry HKCU\\{subkey}"),
        });
    }
    Ok(())
}

/// Recursively deletes `HKEY_CURRENT_USER\<subkey>`. Succeeds idempotently if missing.
pub fn delete_hkcu_tree(subkey: &str) -> Result<()> {
    if !hkcu_key_exists(subkey) {
        return Ok(());
    }
    let wide_subkey = to_wide_null(subkey);
    let res = unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR::from_raw(wide_subkey.as_ptr()))
    };
    if res != ERROR_SUCCESS && res.0 != 2 {
        return Err(DriveShiftError::Win32 {
            operation: "RegDeleteTreeW".into(),
            code: res.0,
            message: format!("Không thể xóa khóa Registry HKCU\\{subkey}"),
        });
    }
    Ok(())
}

/// Deletes a single named value under `HKEY_CURRENT_USER\<subkey>`. Succeeds idempotently if missing.
pub fn delete_hkcu_value(subkey: &str, value_name: &str) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let open_res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
    };
    if open_res.0 == 2 {
        return Ok(());
    }
    if open_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegOpenKeyExW".into(),
            code: open_res.0,
            message: format!("Không thể mở khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = to_wide_null(value_name);
    let del_res = unsafe { RegDeleteValueW(hkey, PCWSTR::from_raw(wide_val.as_ptr())) };
    if del_res != ERROR_SUCCESS && del_res.0 != 2 {
        return Err(DriveShiftError::Win32 {
            operation: "RegDeleteValueW".into(),
            code: del_res.0,
            message: format!("Không thể xóa giá trị Registry HKCU\\{subkey}\\{value_name}"),
        });
    }
    Ok(())
}

/// Enumerates all `(value_name, string_value)` pairs (`REG_SZ` / `REG_EXPAND_SZ`) under `HKCU\<subkey>`.
pub fn enum_hkcu_string_values(subkey: &str) -> Vec<(String, String)> {
    enum_hive_string_values(HKEY_CURRENT_USER, subkey)
}

/// Enumerates all `(value_name, string_value)` pairs (`REG_SZ` / `REG_EXPAND_SZ`) under `HKLM\<subkey>` (read-only).
pub fn enum_hklm_string_values(subkey: &str) -> Vec<(String, String)> {
    enum_hive_string_values(HKEY_LOCAL_MACHINE, subkey)
}

fn enum_hive_string_values(hive: HKEY, subkey: &str) -> Vec<(String, String)> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE | KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let _guard = RegKeyGuard(hkey);

    let mut out = Vec::new();
    let mut index: u32 = 0;
    let mut name_buf = [0u16; 512];
    let mut data_buf = vec![0u8; 4096];

    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut reg_type: u32 = 0;
        let res = unsafe {
            RegEnumValueW(
                hkey,
                index,
                windows::core::PWSTR::from_raw(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut reg_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if res == ERROR_NO_MORE_ITEMS {
            break;
        }
        if res == ERROR_MORE_DATA && data_len as usize > data_buf.len() {
            data_buf.resize(data_len as usize, 0);
            continue;
        }
        if res != ERROR_SUCCESS {
            break;
        }
        index += 1;

        if reg_type == REG_SZ.0 || reg_type == REG_EXPAND_SZ.0 {
            let name = OsString::from_wide(&name_buf[..name_len as usize])
                .to_string_lossy()
                .into_owned();
            let raw_bytes = &data_buf[..data_len as usize];
            let wide_slice: Vec<u16> = raw_bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_le_bytes(c))
                .collect();
            let trimmed_len = wide_slice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(wide_slice.len());
            let val = OsString::from_wide(&wide_slice[..trimmed_len])
                .to_string_lossy()
                .into_owned();
            if !name.is_empty() {
                out.push((name, val));
            }
        }
    }
    out
}

/// Reads a raw `REG_BINARY` value under `HKCU\<subkey>\<value_name>`.
pub fn read_hkcu_binary(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    read_hive_binary(HKEY_CURRENT_USER, subkey, value_name)
}

/// Reads a raw `REG_BINARY` value under `HKLM\<subkey>\<value_name>` (read-only).
pub fn read_hklm_binary(subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    read_hive_binary(HKEY_LOCAL_MACHINE, subkey, value_name)
}

fn read_hive_binary(hive: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = to_wide_null(value_name);
    let mut reg_type = REG_VALUE_TYPE(0);
    let mut byte_len: u32 = 0;

    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut byte_len),
        )
    };
    if q1 != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }

    let mut buf = vec![0u8; byte_len as usize];
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if q2 != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(byte_len as usize);
    Some(buf)
}

/// Writes a raw `REG_BINARY` value under `HKCU\<subkey>\<value_name>` (`asInvoker`).
pub fn write_hkcu_binary(subkey: &str, value_name: &str, data: &[u8]) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let create_res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegCreateKeyExW".into(),
            code: create_res.0,
            message: format!("Không thể tạo khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = to_wide_null(value_name);
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            0,
            REG_BINARY,
            Some(data),
        )
    };
    if set_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegSetValueExW(REG_BINARY)".into(),
            code: set_res.0,
            message: format!("Không thể ghi giá trị nhị phân HKCU\\{subkey}\\{value_name}"),
        });
    }
    Ok(())
}

/// Checks whether a specific named value exists under `HKCU\<subkey>`.
pub fn hkcu_value_exists(subkey: &str, value_name: &str) -> bool {
    hive_value_exists(HKEY_CURRENT_USER, subkey, value_name)
}

/// Checks whether a specific named value exists under `HKLM\<subkey>` (read-only).
pub fn hklm_value_exists(subkey: &str, value_name: &str) -> bool {
    hive_value_exists(HKEY_LOCAL_MACHINE, subkey, value_name)
}

fn hive_value_exists(hive: HKEY, subkey: &str, value_name: &str) -> bool {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }
    let _guard = RegKeyGuard(hkey);
    let wide_val = to_wide_null(value_name);
    let mut reg_type = REG_VALUE_TYPE(0);
    let mut byte_len: u32 = 0;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            None,
            Some(&mut reg_type),
            None,
            Some(&mut byte_len),
        )
    };
    res == ERROR_SUCCESS || res == ERROR_MORE_DATA
}

/// Reads a `REG_DWORD` value from `HKCU\<subkey>\<value_name>`.
pub fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    read_hive_dword(HKEY_CURRENT_USER, subkey, value_name)
}

/// Reads a `REG_DWORD` value from `HKLM\<subkey>\<value_name>` (read-only `asInvoker`).
pub fn read_hklm_dword(subkey: &str, value_name: &str) -> Option<u32> {
    read_hive_dword(HKEY_LOCAL_MACHINE, subkey, value_name)
}

fn read_hive_dword(hive: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = to_wide_null(value_name);
    let mut reg_type = REG_VALUE_TYPE(0);
    let mut data: u32 = 0;
    let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            None,
            Some(&mut reg_type),
            Some((&mut data as *mut u32) as *mut u8),
            Some(&mut byte_len),
        )
    };
    if res == ERROR_SUCCESS && reg_type == REG_DWORD {
        Some(data)
    } else {
        None
    }
}

/// Writes a `REG_DWORD` value to `HKCU\<subkey>\<value_name>` (`asInvoker`).
pub fn write_hkcu_dword(subkey: &str, value_name: &str, value: u32) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let create_res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegCreateKeyExW".into(),
            code: create_res.0,
            message: format!("Không thể tạo khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = to_wide_null(value_name);
    let bytes = value.to_le_bytes();
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR::from_raw(wide_val.as_ptr()),
            0,
            REG_DWORD,
            Some(&bytes),
        )
    };
    if set_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegSetValueExW(REG_DWORD)".into(),
            code: set_res.0,
            message: format!("Không thể ghi giá trị DWORD HKCU\\{subkey}\\{value_name}"),
        });
    }
    Ok(())
}

/// Writes a `REG_EXPAND_SZ` string value to `HKCU\<subkey>`.
pub fn write_hkcu_expand_string(
    subkey: &str,
    value_name: Option<&str>,
    value: &str,
) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let create_res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegCreateKeyExW".into(),
            code: create_res.0,
            message: format!("Không thể tạo khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);

    let wide_val = value_name.map(to_wide_null);
    let val_ptr = wide_val
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR::from_raw(v.as_ptr()));
    let wide_data = to_wide_null(value);
    let bytes: &[u8] = unsafe {
        std::slice::from_raw_parts(
            wide_data.as_ptr() as *const u8,
            wide_data.len() * std::mem::size_of::<u16>(),
        )
    };
    let set_res = unsafe { RegSetValueExW(hkey, val_ptr, 0, REG_EXPAND_SZ, Some(bytes)) };
    if set_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegSetValueExW(REG_EXPAND_SZ)".into(),
            code: set_res.0,
            message: format!("Không thể ghi giá trị REG_EXPAND_SZ HKCU\\{subkey}"),
        });
    }
    Ok(())
}

/// Ensures an `HKCU\<subkey>` exists (even with zero values).
pub fn create_hkcu_key(subkey: &str) -> Result<()> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let create_res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_res != ERROR_SUCCESS {
        return Err(DriveShiftError::Win32 {
            operation: "RegCreateKeyExW".into(),
            code: create_res.0,
            message: format!("Không thể tạo khóa Registry HKCU\\{subkey}"),
        });
    }
    let _guard = RegKeyGuard(hkey);
    Ok(())
}

/// Typed Registry value representation used for lossless UTF-16LE `.reg` backup & pure-Rust restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegRawValue {
    Sz(String),
    ExpandSz(String),
    Dword(u32),
    Binary(Vec<u8>),
    Other { reg_type: u32, data: Vec<u8> },
}

/// Enumerates EVERY value (including default `""` value) under `HKCU\<subkey>` for lossless `.reg` export.
pub fn enum_hkcu_all_values(subkey: &str) -> Vec<(String, RegRawValue)> {
    let wide_subkey = to_wide_null(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(wide_subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE | KEY_READ,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let _guard = RegKeyGuard(hkey);

    let mut out = Vec::new();
    let mut index: u32 = 0;
    let mut name_buf = [0u16; 512];
    let mut data_buf = vec![0u8; 4096];

    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut reg_type: u32 = 0;
        let res = unsafe {
            RegEnumValueW(
                hkey,
                index,
                windows::core::PWSTR::from_raw(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                Some(&mut reg_type),
                Some(data_buf.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        if res == ERROR_NO_MORE_ITEMS {
            break;
        }
        if res == ERROR_MORE_DATA && data_len as usize > data_buf.len() {
            data_buf.resize(data_len as usize, 0);
            continue;
        }
        if res != ERROR_SUCCESS {
            break;
        }
        index += 1;

        let name = OsString::from_wide(&name_buf[..name_len as usize])
            .to_string_lossy()
            .into_owned();
        let raw = &data_buf[..data_len as usize];

        let parsed = if reg_type == REG_SZ.0 || reg_type == REG_EXPAND_SZ.0 {
            let wide_slice: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_le_bytes(c))
                .collect();
            let trimmed_len = wide_slice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(wide_slice.len());
            let s = OsString::from_wide(&wide_slice[..trimmed_len])
                .to_string_lossy()
                .into_owned();
            if reg_type == REG_EXPAND_SZ.0 {
                RegRawValue::ExpandSz(s)
            } else {
                RegRawValue::Sz(s)
            }
        } else if reg_type == REG_DWORD.0 && raw.len() >= 4 {
            RegRawValue::Dword(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
        } else if reg_type == REG_BINARY.0 {
            RegRawValue::Binary(raw.to_vec())
        } else {
            RegRawValue::Other {
                reg_type,
                data: raw.to_vec(),
            }
        };
        out.push((name, parsed));
    }
    out
}
