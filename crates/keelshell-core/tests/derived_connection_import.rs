use keelshell_core::{AppState, AuthMethod, StateStore};

trait Checked<T> {
    fn checked(self, operation: &str) -> T;
}

impl<T, E: std::fmt::Debug> Checked<T> for Result<T, E> {
    #[track_caller]
    fn checked(self, operation: &str) -> T {
        match self {
            Ok(value) => value,
            Err(error) => panic!("{operation}: {error:?}"),
        }
    }
}

impl<T> Checked<T> for Option<T> {
    #[track_caller]
    fn checked(self, operation: &str) -> T {
        self.unwrap_or_else(|| panic!("{operation}: missing value"))
    }
}

#[test]
fn imports_and_exports_the_keelshell_format_derived_from_local_connections() {
    let document = include_str!("fixtures/derived_connections.json");
    let mut state = AppState::default();
    let report = state
        .import_connections(document)
        .checked("derived JSON import");
    assert_eq!(report.added, 5);
    assert_eq!(report.skipped, 0);
    assert_eq!(state.connections.len(), 5);
    assert!(
        state
            .connections
            .iter()
            .all(|connection| connection.auth == AuthMethod::Password
                && connection.credential_ref.is_none()
                && connection.host == "127.0.0.1")
    );
    let loopback = state
        .connections
        .iter()
        .find(|connection| connection.port == 10023 && connection.username == "root")
        .checked("imported endpoint");
    assert_eq!(loopback.group, "公司/京东云");
    assert_eq!(
        state
            .folder_path(state.folder_id_of(loopback.id).checked("folder"))
            .as_deref(),
        Some("公司/京东云")
    );
    let temp = tempfile::tempdir().checked("temp dir");
    let store = StateStore::new(temp.path().join("state.json"));
    let saved = store.save(&state).checked("save imported state");
    assert_eq!(StateStore::new(store.path()).load().checked("load"), saved);
    let export = state.export_connections().checked("export");
    let exported: serde_json::Value = serde_json::from_str(&export).checked("valid export JSON");
    assert_eq!(exported["schema_version"], 1);
    assert!(exported["connections"].as_array().is_some_and(|rows| {
        rows.iter().all(|row| {
            row.get("credential_ref").is_none()
                && row.get("password").is_none()
                && row["auth"]["type"] == "password"
        })
    }));
    let restore = store.load().checked("reload");
    let mut round_trip = AppState::default();
    assert_eq!(
        round_trip
            .import_connections(&export)
            .checked("reimport")
            .added,
        5
    );
    assert_eq!(round_trip.connections.len(), restore.connections.len());
}
