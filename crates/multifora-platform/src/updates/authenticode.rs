//! Проверка цепочки Authenticode и сертификата издателя обновления.

use super::invalid;
use std::{fs::File, io, path::Path};

const PUBLISHER: Option<&str> = option_env!("MULTIFORA_PUBLISHER_SHA256");

pub(super) fn configured() -> bool {
    PUBLISHER.is_some_and(|pin| pin.len() == 64 && pin.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

pub(super) fn verify(path: &Path, file: &File) -> io::Result<()> {
    let expected = PUBLISHER
        .filter(|_| configured())
        .ok_or_else(|| invalid("В этой сборке не настроен сертификат издателя обновлений"))?;
    let actual = certificate_digest(path, file)?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(invalid(
            "Сертификат подписавшего обновление издателя не совпадает с ожидаемым",
        ))
    }
}

#[cfg(windows)]
fn certificate_digest(path: &Path, file: &File) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::{mem::size_of, os::windows::io::AsRawHandle, ptr, slice};
    use windows_sys::Win32::Security::WinTrust::{
        WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
        WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2,
        WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
        WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT, WTD_REVOKE_WHOLECHAIN, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };

    let path = crate::paths::wide_api_path(path)?;
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        hFile: file.as_raw_handle(),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
        ..Default::default()
    };
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: дескриптор файла, его имя и структуры WinTrust действительны до закрытия состояния.
    let status = unsafe {
        WinVerifyTrust(
            ptr::null_mut(),
            &mut policy,
            (&mut data as *mut WINTRUST_DATA).cast(),
        )
    };
    let digest = if status == 0 {
        // SAFETY: Windows владеет состоянием и сертификатом до WTD_STATEACTION_CLOSE.
        // Проверяем указатели и копируем только хеш DER-сертификата основного подписанта.
        unsafe {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            if provider.is_null() {
                None
            } else {
                let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
                if signer.is_null() {
                    None
                } else {
                    WTHelperGetProvCertFromChain(signer, 0)
                        .as_ref()
                        .and_then(|entry| entry.pCert.as_ref())
                        .filter(|cert| !cert.pbCertEncoded.is_null() && cert.cbCertEncoded != 0)
                        .map(|cert| {
                            let der = slice::from_raw_parts(
                                cert.pbCertEncoded,
                                cert.cbCertEncoded as usize,
                            );
                            format!("{:x}", Sha256::digest(der))
                        })
                }
            }
        }
    } else {
        None
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: закрывается только состояние, которое мог открыть предыдущий вызов с теми же структурами.
    if !data.hWVTStateData.is_null() {
        unsafe {
            WinVerifyTrust(
                ptr::null_mut(),
                &mut policy,
                (&mut data as *mut WINTRUST_DATA).cast(),
            );
        }
    }
    digest.ok_or_else(|| {
        invalid(format!(
            "Не удалось подтвердить подпись Authenticode установщика (0x{:08x})",
            status as u32
        ))
    })
}

#[cfg(not(windows))]
fn certificate_digest(_path: &Path, _file: &File) -> io::Result<String> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    // Проверяет отказ Windows при проверке неподписанного установщика.
    #[test]
    fn windows_rejects_an_unsigned_installer() {
        let scratch = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let path = scratch.path().join("unsigned.exe");
        std::fs::write(&path, b"unsigned").unwrap();
        let file = File::open(&path).unwrap();
        assert!(certificate_digest(&path, &file).is_err());
    }
}
