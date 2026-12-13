//! Bardwidth v0.18.0 | Distinguish portable updates from operating system packages.

/// Package identity does not prove Store acquisition. Sideloaded MSIX uses the same guard.
pub(crate) fn packaged_installation() -> Result<bool, String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        }
        let mut length = 0;
        // A null buffer asks Windows whether this process has package identity.
        let result = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
        package_result(result)
    }
    #[cfg(target_os = "linux")]
    {
        super::linux::packaged_installation()
    }
}

#[cfg(any(windows, test))]
fn package_result(result: i32) -> Result<bool, String> {
    match result {
        122 => Ok(true),
        15700 => Ok(false),
        _ => Err(format!(
            "Windows could not identify this installation. Automatic component changes are unavailable. Error {result}."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unexpected_windows_errors_never_enable_portable_updates() {
        assert_eq!(package_result(122), Ok(true));
        assert_eq!(package_result(15700), Ok(false));
        for error in [0, 5, 87, -1] {
            assert!(package_result(error).is_err());
        }
    }
}
