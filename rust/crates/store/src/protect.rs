//! Šifrování tajných hodnot účtem přihlášeného uživatele Windows (DPAPI).

#[cfg(windows)]
mod system {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr().cast_mut(),
        }
    }

    unsafe fn take(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        unsafe {
            let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            data
        }
    }

    pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        unsafe {
            let done = CryptProtectData(
                &blob(plain),
                null(),
                null(),
                null(),
                null(),
                flags,
                &mut output,
            );
            (done != 0).then(|| take(output))
        }
    }

    pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        unsafe {
            let done = CryptUnprotectData(
                &blob(sealed),
                null_mut(),
                null(),
                null(),
                null(),
                flags,
                &mut output,
            );
            (done != 0).then(|| take(output))
        }
    }
}

/// Mimo Windows se aplikace jen vyvíjí a testuje, hodnoty se tu nešifrují.
#[cfg(not(windows))]
mod system {
    pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        Some(plain.to_vec())
    }

    pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
        Some(sealed.to_vec())
    }
}

pub fn seal(text: &str) -> Option<Vec<u8>> {
    system::seal(text.as_bytes())
}

pub fn open(sealed: &[u8]) -> Option<String> {
    system::open(sealed).and_then(|plain| String::from_utf8(plain).ok())
}
