use reqwest::{Client, StatusCode};
use rustytavern_server::protocol::{Connection, DISCOVERY};
use serde_json::{Value, json};
use std::{fs, process::Command, time::Duration};

#[tokio::test]
async fn one_daemon_owns_a_home_until_shutdown() {
    let home = tempfile::tempdir().unwrap();
    let cli = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_rustytavern-cli"))
            .arg("--home")
            .arg(home.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let path = home.path().join(DISCOVERY);
    assert_eq!(cli(&["stop"])["stopped"], false);
    assert!(!path.exists());
    cli(&["session", "list"]);
    let connection = || serde_json::from_slice::<Connection>(&fs::read(&path).unwrap()).unwrap();
    let first = connection();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    let other = Command::new(env!("CARGO_BIN_EXE_rustytavernd"))
        .arg("--home")
        .arg(home.path())
        .output()
        .unwrap();
    assert!(!other.status.success());
    cli(&["config", "show"]);
    assert!(connection().token == first.token);
    assert_eq!(cli(&["stop"])["stopped"], true);
    for _ in 0..100 {
        if !path.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!path.exists());
    cli(&["session", "list"]);
    assert!(connection().token != first.token);
    cli(&["stop"]);
}

#[tokio::test]
async fn browser_access_limits_and_settings_conflicts() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    fs::write(
        root.join("config.toml"),
        "[providers.sample]\nkind = 'custom'\nmodel = 'fixture'\napi_key = 'test-only-value'\n",
    )
    .unwrap();
    let server = tokio::spawn(rustytavern_server::serve(
        root.into(),
        0,
        root.into(),
        false,
    ));
    let path = root.join(DISCOVERY);
    for _ in 0..100 {
        if path.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let connection: Connection = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for command in [None, Some("web")] {
        let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_rustytavern-cli"))
            .arg("--home")
            .arg(root)
            .args(command)
            .output()
            .await
            .unwrap();
        assert!(!output.status.success());
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["code"], "missing_ui");
    }
    fs::write(root.join("index.html"), "test").unwrap();
    let http = Client::builder().no_proxy().build().unwrap();
    let url = |path: &str| format!("http://127.0.0.1:{}/api/v1/{path}", connection.port);
    let get = || http.get(url("bootstrap"));
    assert_eq!(
        get().send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get()
            .header("Origin", "https://example.org")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let control = |action: &str| {
        http.post(url(&format!("control/{action}")))
            .json(&json!({}))
    };
    let link: Value = control("web")
        .bearer_auth(&connection.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        link["url"],
        format!("http://127.0.0.1:{}/", connection.port)
    );
    for site in ["cross-site", "same-site"] {
        assert_eq!(
            http.get(link["url"].as_str().unwrap())
                .header("Sec-Fetch-Site", site)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        assert_eq!(
            get()
                .header("Sec-Fetch-Site", site)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        control("stop")
            .header("Sec-Fetch-Site", "same-origin")
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let state: Value = get()
        .header("Sec-Fetch-Site", "same-origin")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!state.to_string().contains("test-only-value"));
    assert_eq!(state["config"]["providers"]["sample"]["configured"], true);
    let invalid: Value = http.post(url("commands"))
        .header("Sec-Fetch-Site", "same-origin")
        .json(&json!({"command":{"op":"config","command":{"op":"provider","api_key":"test-only-value"}}}))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(invalid["code"], "invalid_json");
    assert!(invalid["detail"].as_str().unwrap().contains("name"));
    assert!(!invalid.to_string().contains("test-only-value"));
    let save = || {
        http.post(url("settings"))
            .header("Sec-Fetch-Site", "same-origin")
            .json(&json!({"tag":state["tag"],"default_provider":"sample"}))
            .send()
    };
    assert!(save().await.unwrap().status().is_success());
    assert_eq!(
        save().await.unwrap().status(),
        StatusCode::PRECONDITION_FAILED
    );
    let result = control("stop")
        .bearer_auth(connection.token)
        .send()
        .await
        .unwrap();
    assert!(result.status().is_success());
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
