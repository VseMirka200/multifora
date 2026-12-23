use super::*;
use crate::updates::{release_check, DOWNLOAD};
use serde_json::json;

#[test]
fn stages_only_complete_verified_preview_downloads_and_cleans_failed_attempts() {
    let sandbox = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let payload = b"fixture";
    let tag = format!("v2.0.3-preview.{}", "a".repeat(40));
    let installer = "Multifora-Setup-2.0.3.exe";
    let checksum = format!("{installer}.sha256");
    let checksum_data = format!("{}  {installer}\n", hex::encode(Sha256::digest(payload)));
    let portable = Channel::Preview.signed_portable_name();
    let release = json!({"tag_name":tag,"draft":false,"prerelease":true,"assets":[
        {"name":installer,"size":payload.len(),"browser_download_url":format!("{DOWNLOAD}/{tag}/{installer}")},
        {"name":checksum,"size":checksum_data.len(),"browser_download_url":format!("{DOWNLOAD}/{tag}/{checksum}")},
        {"name":portable,"size":100,"browser_download_url":format!("{DOWNLOAD}/{tag}/{portable}")}
    ]});
    let check = release_check(&json!([release]), "2.0.2", Channel::Preview).unwrap();
    for (bytes, result) in [
        (payload.as_slice(), None),
        (b"corrupt".as_slice(), Some(io::ErrorKind::InvalidData)),
        (b"short".as_slice(), Some(io::ErrorKind::InvalidData)),
        (b"too long".as_slice(), Some(io::ErrorKind::InvalidData)),
    ] {
        let attempt = stage(
            check.clone(),
            sandbox.path(),
            &Cancellation::default(),
            &mut |_| {},
            |asset| {
                Ok(io::Cursor::new(if asset.name == installer {
                    bytes
                } else {
                    checksum_data.as_bytes()
                }))
            },
        );
        match result {
            None => {
                let prepared = attempt.ok().unwrap();
                assert_eq!(fs::read(&prepared.path).unwrap(), payload);
                assert!(prepared.verified_file().is_ok());
                fs::write(&prepared.path, b"corrupt").unwrap();
                assert_eq!(
                    prepared.verified_file().unwrap_err().kind(),
                    io::ErrorKind::InvalidData
                );
                drop(prepared);
            }
            Some(kind) => assert_eq!(attempt.err().unwrap().kind(), kind),
        }
        assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 0);
    }

    let cancel = Cancellation::default();
    let cancelled = stage(
        check.clone(),
        sandbox.path(),
        &cancel,
        &mut |_| cancel.cancel(),
        |_| Ok(io::Cursor::new(checksum_data.as_bytes())),
    );
    assert_eq!(cancelled.err().unwrap().kind(), io::ErrorKind::Interrupted);
    let offline = stage(
        check,
        sandbox.path(),
        &Cancellation::default(),
        &mut |_| {},
        |asset| {
            if asset.name == installer {
                return Err(io::Error::from(io::ErrorKind::NotConnected));
            }
            Ok(io::Cursor::new(checksum_data.as_bytes()))
        },
    );
    assert_eq!(offline.err().unwrap().kind(), io::ErrorKind::NotConnected);
    assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 0);
}
