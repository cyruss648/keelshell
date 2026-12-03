//! Architecture guard for the remote-only product boundary. Test fixtures may
//! use local processes, but shipped application/session source must not create
//! a local shell or reintroduce the removed terminal backend.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

fn compact_production_source(source: &str) -> String {
    // Git can check out CRLF on Windows; line endings must not change whether
    // a trailing inline test module is distinguished from shipped code.
    let normalized = source.replace("\r\n", "\n");
    // A leading inner cfg excludes the entire external fixture module from
    // shipped code. Do not infer this from a path or an outer module attribute.
    if normalized.trim_start().starts_with("#![cfg(test)]\n") {
        return String::new();
    }
    normalized
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

#[test]
fn whole_file_test_cfg_is_recognized_only_as_the_leading_inner_attribute() {
    let fixture = "#![cfg(test)]\nuse std::process::Command;";
    let production = "fn remote() {}\n#![cfg(test)]\nuse std::process::Command;";
    let outer = "#[cfg(test)]\nmod fixtures;\nuse std::process::Command;";
    for newline in ["\n", "\r\n"] {
        assert!(compact_production_source(&fixture.replace('\n', newline)).is_empty());
        for source in [production, outer] {
            assert!(
                compact_production_source(&source.replace('\n', newline))
                    .contains("std::process::Command")
            );
        }
    }
}

fn inspect_sources(path: &Path) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(path)? {
        let path = entry?.path();
        if path.is_dir() {
            inspect_sources(&path)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path)?;
            // Inline unit-test modules at the end of a source file may use an
            // OS process to validate remote shell syntax. A cfg(test) on an
            // external module or helper must not hide the production code
            // which follows it (notably main.rs and workspace.rs).
            let compact = compact_production_source(&source);
            for forbidden in [
                "portable_pty",
                "PtySession",
                "PtyCommand",
                "native_pty_system",
                "default_shell",
                "TerminalView::local",
                "fnlocal(",
                "std::process::Command",
                "tokio::process::Command",
            ] {
                assert!(
                    !compact.contains(forbidden),
                    "remote-only product boundary: {} contains {forbidden}",
                    path.display()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn source_guard_recognizes_inline_test_modules_with_lf_and_crlf() {
    let source = "fn remote() {}\n#[cfg(test)]\nmod tests {\nstd::process::Command\n}";
    for source in [source.to_owned(), source.replace('\n', "\r\n")] {
        assert_eq!(compact_production_source(&source), "fnremote(){}");
    }
}

#[test]
fn external_test_module_does_not_hide_following_production_for_either_line_ending() {
    let source = "#[cfg(test)]\nmod tests;\nfn run() { std::process::Command; }";
    for source in [source.to_owned(), source.replace('\n', "\r\n")] {
        assert!(compact_production_source(&source).contains("std::process::Command"));
    }
}

fn dependency_packages(table: &toml::value::Table) -> Vec<String> {
    table
        .iter()
        .map(|(alias, specification)| {
            specification
                .as_table()
                .and_then(|table| table.get("package"))
                .and_then(toml::Value::as_str)
                .map_or_else(|| alias.clone(), ToOwned::to_owned)
        })
        .collect()
}

fn dependency_packages_in_sections(document: &toml::Value, sections: &[&str]) -> Vec<String> {
    fn visit(value: &toml::Value, sections: &[&str], packages: &mut Vec<String>) {
        let Some(table) = value.as_table() else {
            return;
        };
        for (key, nested) in table {
            if sections.iter().any(|section| *section == key) {
                if let Some(dependencies) = nested.as_table() {
                    packages.extend(dependency_packages(dependencies));
                }
            } else {
                visit(nested, sections, packages);
            }
        }
    }

    let mut packages = Vec::new();
    visit(document, sections, &mut packages);
    packages
}

#[test]
fn dependency_scan_resolves_package_aliases() -> Result<(), Box<dyn Error>> {
    let document: toml::Value = toml::from_str(
        "[dependencies]\nlocal-shell = { package = \"portable-pty\", version = \"1.0\" }\n",
    )?;
    assert_eq!(
        dependency_packages_in_sections(&document, &["dependencies"]),
        ["portable-pty"]
    );
    Ok(())
}

#[test]
fn product_sources_cannot_restore_a_local_shell_fallback() -> Result<(), Box<dyn Error>> {
    // Cargo supplies the current checkout at runtime; a relocated target cache
    // can still contain compile-time paths from the previous repository location.
    let session = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    inspect_sources(&session.join("src"))?;
    inspect_sources(&session.join("../keelshell-app/src"))?;
    assert!(!session.join("src/pty.rs").exists());
    Ok(())
}

#[test]
fn manifests_do_not_depend_on_a_local_terminal_backend() -> Result<(), Box<dyn Error>> {
    // Cargo supplies the current checkout at runtime; a relocated target cache
    // can still contain compile-time paths from the previous repository location.
    let session = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let session_manifest = session.join("Cargo.toml");
    let session_document: toml::Value = toml::from_str(&fs::read_to_string(&session_manifest)?)?;
    for package in dependency_packages_in_sections(
        &session_document,
        &["dependencies", "dev-dependencies", "build-dependencies"],
    ) {
        assert!(
            !matches!(package.as_str(), "portable-pty" | "nix"),
            "local terminal backend dependency remains in {}",
            session_manifest.display()
        );
    }

    // The root workspace table owns versions for all members. It can contain
    // platform/process dependencies used by other crates, so only reject the
    // removed PTY backend there. A workspace declaration is not a dependency
    // of this package.
    let workspace_manifest = session.join("../../Cargo.toml");
    let workspace_document: toml::Value =
        toml::from_str(&fs::read_to_string(&workspace_manifest)?)?;
    let workspace_dependencies = workspace_document
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table)
        .map(dependency_packages)
        .unwrap_or_default();
    assert!(
        !workspace_dependencies
            .iter()
            .any(|package| package == "portable-pty"),
        "local terminal backend dependency remains in {}",
        workspace_manifest.display()
    );
    Ok(())
}
