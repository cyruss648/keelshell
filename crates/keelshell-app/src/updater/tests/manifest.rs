//! Consent must survive every boundary between the first check and placement.

use super::super::{
    ManifestSnapshot, UpdateError, apply_update, hex_file_digest, installed_layout_matches,
    packaged_binary_path, platform_name, target_triple, validate_manifest_snapshot,
    validate_payload,
};
#[cfg(unix)]
use super::assert_both_validators_reject;
use super::{companion_payload, test_release, write_test_manifest};
use std::{fs, io::Write};

#[test]
fn another_valid_manifest_at_the_same_path_cannot_use_the_reviewed_digest() {
    let (_owned, payload, target, mut manifest) = companion_payload();
    let release = test_release(&target);
    let original = validate_payload(&payload, &release).expect("initial approval");
    let path = payload.join("package-manifest.json");
    let expected = &original.manifest_digest;
    assert_eq!(&hex_file_digest(&path).expect("approved bytes"), expected);

    // The original and replacement have identical platform, version, paths
    // and binaries. Both are admissible when separately reviewed.
    manifest["icon_source_sha256"] = serde_json::json!("1".repeat(64));
    write_test_manifest(&payload, &manifest);
    let approved_again = validate_payload(&payload, &release).expect("independent approval");
    assert_ne!(approved_again.manifest_digest, *expected);
    assert_eq!(
        ManifestSnapshot::reviewed(&payload, expected).err(),
        Some(UpdateError::Checksum)
    );
    assert_eq!(
        ManifestSnapshot::reviewed(&payload, "irrelevant").err(),
        Some(UpdateError::Invalid)
    );
    ManifestSnapshot::reviewed(&payload, &approved_again.manifest_digest)
        .expect("independent approval matches the replacement");
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("manifest")
        .write_all(b"\n")
        .expect("new bytes, same JSON");
    assert_eq!(
        ManifestSnapshot::reviewed(&payload, &approved_again.manifest_digest).err(),
        Some(UpdateError::Checksum)
    );
    assert!(!payload.join(".backup").exists());
}

#[test]
fn a_verified_reader_never_reopens_a_new_manifest_to_select_files() {
    let (owned, payload, target, mut manifest) = companion_payload();
    let release = test_release(&target);
    let original = validate_payload(&payload, &release).expect("first validation");
    let approved = ManifestSnapshot::reviewed(&payload, &original.manifest_digest)
        .expect("helper checks the original bytes");
    let extra = "previously-unlisted";
    fs::write(payload.join(extra), b"replacement").expect("new resource");
    manifest["files"][extra] =
        serde_json::json!(hex_file_digest(&payload.join(extra)).expect("new digest"));
    write_test_manifest(&payload, &manifest);
    let replacement = validate_payload(&payload, &release).expect("valid replacement");
    assert_eq!(replacement.files.len(), original.files.len() + 1);

    let root = owned.path().join("installation");
    let binary = root.join(packaged_binary_path(platform_name()).expect("app path"));
    fs::create_dir_all(binary.parent().expect("app parent")).expect("installation");
    fs::write(&binary, b"old app").expect("old app");
    fs::write(root.join(extra), b"preserved").expect("unlisted data");
    apply_update(&payload, &root, &binary, &target, approved).expect("only the reviewed plan");
    assert_eq!(fs::read(&binary).expect("app"), b"new application");
    assert_eq!(fs::read(root.join(extra)).expect("untouched"), b"preserved");
    assert!(!payload.join(".backup").join(extra).exists());
}

#[test]
fn reviewed_manifest_still_requires_intact_files_and_the_right_layout() {
    let (owned, payload, target, _) = companion_payload();
    let original = validate_payload(&payload, &test_release(&target)).expect("initial approval");
    let approved = ManifestSnapshot::reviewed(&payload, &original.manifest_digest).expect("match");
    let app = packaged_binary_path(platform_name()).expect("app path");
    let root = owned.path().join("installation");
    let binary = root.join(app);
    assert_eq!(target_triple().as_ref(), Some(&target));
    assert!(installed_layout_matches(&binary, &root, &target));
    assert!(!installed_layout_matches(&binary, owned.path(), &target));
    assert!(!installed_layout_matches(
        &binary.with_file_name("different"),
        &root,
        &target
    ));
    assert!(!installed_layout_matches(&binary, &root, "other-platform"));
    fs::write(payload.join(app), b"unapproved application").expect("change payload");
    assert_eq!(
        validate_manifest_snapshot(&payload, &target, None, approved).err(),
        Some(UpdateError::Invalid)
    );
    assert!(!root.exists());
}

#[test]
fn missing_empty_and_oversize_manifests_cannot_release_staging() {
    let (_owned, payload, target, _) = companion_payload();
    let plan = validate_payload(&payload, &test_release(&target)).expect("initial approval");
    let path = payload.join("package-manifest.json");
    fs::remove_file(&path).expect("remove manifest");
    assert!(ManifestSnapshot::reviewed(&payload, &plan.manifest_digest).is_err());
    let file = fs::File::create(path).expect("empty manifest");
    assert!(ManifestSnapshot::reviewed(&payload, &plan.manifest_digest).is_err());
    file.set_len(16 * 1024 * 1024 + 1)
        .expect("oversize manifest");
    assert!(ManifestSnapshot::reviewed(&payload, &plan.manifest_digest).is_err());
    assert!(payload.exists() && !payload.join(".backup").exists());
}

#[cfg(unix)]
#[test]
fn a_group_execute_bit_cannot_substitute_for_owner_execute() {
    use std::os::unix::fs::PermissionsExt;
    let (_owned, payload, target, _) = companion_payload();
    let app = payload.join(packaged_binary_path(platform_name()).expect("app path"));
    fs::set_permissions(&app, fs::Permissions::from_mode(0o610)).expect("group execute only");
    assert_both_validators_reject(&payload, &target, UpdateError::Invalid);
}

#[test]
fn rollback_cannot_overwrite_a_new_destination_or_retry_it_as_an_old_file() {
    use super::super::{install_files, install_plan};
    for existing in [false, true] {
        let (owned, payload, target, _) = companion_payload();
        let plan = validate_payload(&payload, &test_release(&target)).expect("verified plan");
        let root = owned.path().join("installation");
        let destination = root.join(&plan.files[0].relative);
        fs::create_dir_all(destination.parent().expect("parent")).expect("install root");
        if existing {
            fs::write(&destination, b"original").expect("old image");
        }
        let result = install_files(&payload, &root, &plan, |_, destination, _| {
            fs::write(destination, b"unrelated new file").expect("other writer");
            Err(UpdateError::Busy)
        });
        assert_eq!(result.err(), Some(UpdateError::RecoveryRequired));
        assert_eq!(
            fs::read(&destination).expect("other file"),
            b"unrelated new file"
        );
        if existing {
            assert_eq!(
                fs::read(payload.join(".backup").join(&plan.files[0].relative)).expect("original"),
                b"original"
            );
        }
        assert_eq!(
            install_plan(&payload, &root, &plan).err(),
            Some(UpdateError::RecoveryRequired)
        );
    }
}

#[test]
fn rollback_never_removes_a_changed_earlier_placement() {
    use super::super::{install_files, placement};
    let (owned, payload, target, _) = companion_payload();
    let plan = validate_payload(&payload, &test_release(&target)).expect("plan");
    let root = owned.path().join("installation");
    let first = root.join(&plan.files[0].relative);
    fs::create_dir_all(first.parent().expect("parent")).expect("install root");
    fs::write(&first, b"old").expect("old bytes");
    let result = install_files(&payload, &root, &plan, |source, destination, file| {
        if destination == first {
            placement::copy_new_file(source, destination, file)
        } else {
            let length = fs::read(&first).expect("installed file").len();
            fs::write(&first, vec![b'x'; length]).expect("change bytes in place");
            Err(UpdateError::Checksum)
        }
    });
    assert_eq!(result.err(), Some(UpdateError::RecoveryRequired));
    assert!(
        fs::read(&first)
            .expect("unrelated contents retained")
            .iter()
            .all(|byte| *byte == b'x')
    );
    assert_eq!(
        fs::read(payload.join(".backup").join(&plan.files[0].relative)).expect("old bytes"),
        b"old"
    );
}
