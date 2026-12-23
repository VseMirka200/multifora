use super::*;
use serde_json::json;

#[test]
fn stable_release_offers_only_signed_packages_for_in_app_updates() {
    let tag = "v3.1.0";
    let release_asset = |name| json!({"name": name, "size": 100, "browser_download_url": format!("{DOWNLOAD}/{tag}/{name}")});
    let mut release = json!({
        "tag_name": "v3.1.0", "draft": false, "prerelease": false,
        "html_url": "https://example.org/other",
        "assets": [
            release_asset("Multifora-Setup-3.1.0.exe"),
            release_asset("Multifora-Setup-3.1.0.exe.sha256"),
            release_asset("Multifora-Rust-Manual-Win64.zip")
        ]
    });
    let update = release_check(&release, "3.0.0", Channel::Production).unwrap();
    assert_eq!(update.comparison, Some(Ordering::Less));
    assert!(!update.installer_available());
    assert_eq!(
        update.release_url.as_deref(),
        Some("https://github.com/VseMirka200/multifora/releases/tag/v3.1.0")
    );
    assert!(release_check(&release, "3.0.0", Channel::Preview).is_err());
    release["assets"] = json!([
        release_asset("Multifora-Setup-3.1.0.exe"),
        release_asset("Multifora-Rust-Win64.zip")
    ]);
    assert!(!release_check(&release, "3.0.0", Channel::Production)
        .unwrap()
        .installer_available());
    release["assets"]
        .as_array_mut()
        .unwrap()
        .push(release_asset("Multifora-Setup-3.1.0.exe.sha256"));
    assert!(release_check(&release, "3.0.0", Channel::Production)
        .unwrap()
        .installer_available());
    release["assets"] = json!([
        release_asset("Multifora-Rust-Setup-3.1.0.exe"),
        release_asset("Multifora-Rust-Setup-3.1.0.exe.sha256")
    ]);
    assert!(release_check(&release, "3.0.0", Channel::Production)
        .unwrap()
        .installer_available());
}

#[test]
fn preview_selects_newest_published_version_and_accepts_commit_suffix() {
    let tag = format!("v3.1.0-preview.{}", "a".repeat(40));
    let releases = json!([
        {"tag_name": "v4.0.0-preview", "draft": true, "prerelease": true},
        {"tag_name": "v5.0.0-preview.bad", "draft": false, "prerelease": true},
        {"tag_name": "v4.1.0", "draft": false, "prerelease": false},
        {"tag_name": tag, "draft": false, "prerelease": true},
        {"tag_name": "v3.1.0-preview", "draft": false, "prerelease": true}
    ]);
    let update = release_check(&releases, "3.0.0", Channel::Preview).unwrap();
    assert_eq!(update.latest, tag);
    assert_eq!(update.comparison, Some(Ordering::Less));
}

#[test]
fn no_published_preview_does_not_report_an_up_to_date_installation() {
    let releases = json!([{
        "tag_name": "v3.1.0", "draft": false, "prerelease": false
    }]);
    let update = release_check(&releases, "3.0.0", Channel::Preview).unwrap();
    assert_eq!(update.comparison, None);
    assert_eq!(update.release_url, None);
    assert!(!update.installer_available());
}

#[test]
fn metadata_redirects_stay_in_the_official_api() {
    for url in [
        "https://api.github.com/repos/VseMirka200/multifora-malicious/releases",
        "https://github.com/VseMirka200/multifora/releases",
        "http://api.github.com/repos/VseMirka200/multifora/releases",
    ] {
        assert!(!approved(&Url::parse(url).unwrap(), true));
    }
    assert!(approved(
        &Url::parse(&format!("{API}/releases")).unwrap(),
        true
    ));
}
