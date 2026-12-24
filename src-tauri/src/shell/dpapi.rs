//! Zero-dependency Windows DPAPI credential encryption/decryption (`crypt32` + `kernel32` FFI).
//! Refuses plaintext fallback on non-Windows targets.

use crate::shell::error::{AppError, AppResult};

#[cfg(windows)]
#[allow(dead_code)]
pub fn protect(bytes: &[u8]) -> AppResult<Vec<u8>> {
    crypt(bytes, true)
}

#[cfg(windows)]
#[allow(dead_code)]
pub fn unprotect(bytes: &[u8]) -> AppResult<Vec<u8>> {
    crypt(bytes, false)
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn protect(_bytes: &[u8]) -> AppResult<Vec<u8>> {
    Err(AppError::Internal(
        "此平台不支持 Windows DPAPI，已拒绝明文保存凭据".to_string(),
    ))
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn unprotect(_bytes: &[u8]) -> AppResult<Vec<u8>> {
    Err(AppError::Internal(
        "此平台不支持 Windows DPAPI，无法解密凭据".to_string(),
    ))
}

#[cfg(windows)]
fn crypt(bytes: &[u8], encrypt: bool) -> AppResult<Vec<u8>> {
    use std::ptr::null_mut;
    use std::sync::atomic::{compiler_fence, Ordering};

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            data_in: &DataBlob,
            data_descr: *const u16,
            optional_entropy: *mut DataBlob,
            reserved: *mut (),
            prompt_struct: *mut (),
            flags: u32,
            data_out: &mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            data_in: &DataBlob,
            data_descr: *mut *mut u16,
            optional_entropy: *mut DataBlob,
            reserved: *mut (),
            prompt_struct: *mut (),
            flags: u32,
            data_out: &mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(mem: *mut u8) -> *mut u8;
    }

    /// RAII guard for Win32 `LocalAlloc` buffers returned by DPAPI.
    /// Zeroes memory with volatile writes + compiler fence before calling `LocalFree`.
    struct LocalAllocGuard {
        ptr: *mut u8,
        len: usize,
    }

    impl Drop for LocalAllocGuard {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` was allocated by DPAPI with `LocalAlloc` of `self.len` bytes.
                unsafe {
                    for i in 0..self.len {
                        std::ptr::write_volatile(self.ptr.add(i), 0);
                    }
                    compiler_fence(Ordering::SeqCst);
                    LocalFree(self.ptr);
                }
            }
        }
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    let fail =
        || AppError::Internal("Windows DPAPI 凭据加解密失败，请检查当前用户或凭据文件".to_string());

    let input = DataBlob {
        cb_data: bytes.len().try_into().map_err(|_| fail())?,
        pb_data: bytes.as_ptr().cast_mut(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: null_mut(),
    };

    // SAFETY: DPAPI reads `input` immutably and allocates `output.pb_data` via LocalAlloc.
    // `LocalAllocGuard` guarantees volatile zeroing + `LocalFree` even on early unwind.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                std::ptr::null(),
                null_mut(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };

        if ok == 0 || output.pb_data.is_null() {
            return Err(fail());
        }

        let len = output.cb_data as usize;
        let _guard = LocalAllocGuard {
            ptr: output.pb_data,
            len,
        };
        let result = std::slice::from_raw_parts(output.pb_data, len).to_vec();
        Ok(result)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_and_tamper_detection() {
        let plain = b"swiss-template-secret-token";
        let mut cipher = protect(plain).expect("protect");
        assert_ne!(cipher.as_slice(), plain);
        assert_eq!(unprotect(&cipher).expect("unprotect"), plain);

        cipher[0] ^= 0xFF;
        assert!(unprotect(&cipher).is_err());
    }

    #[test]
    fn dpapi_roundtrip_empty_plaintext() {
        let cipher = protect(b"").expect("protect empty");
        assert!(!cipher.is_empty());
        assert_eq!(unprotect(&cipher).expect("unprotect empty"), b"");
    }
}
