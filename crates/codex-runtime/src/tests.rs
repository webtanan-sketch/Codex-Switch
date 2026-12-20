use super::*;
use serde_json::Value;
use std::io::{BufRead, Cursor};
use transport::MAX_FRAME;

fn initialize_reply(home: &Path) -> Value {
    json!({
        "id": 1,
        "result": {
            "codexHome": home,
            "platformFamily": "windows",
            "platformOs": "windows",
            "userAgent": "codex_cli_rs/0.174.0",
            "futureField": true
        }
    })
}

#[test]
fn project_catalog_passes_cwd_and_discards_responses_from_other_projects() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let project = home.join("Project A");
    let other_project = home.join("Project B");
    let nested_project = project.join("nested");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&other_project).unwrap();
    fs::create_dir(&nested_project).unwrap();
    for (cwd, accepted) in [
        (project.clone(), true),
        (other_project, false),
        (nested_project, false),
        (PathBuf::from("Project A"), false),
    ] {
        let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
        for reply in [
            initialize_reply(&home),
            json!({"id":2,"result":{"data":[{"id":"fixture","name":"یادداشت","cwd":cwd,
                "preview":"SENSITIVE_FIXTURE","path":"SENSITIVE_FIXTURE"}],"nextCursor":"page-two"}}),
        ] {
            let frame = format!("{reply}\n");
            sender
                .send(read_frame(&mut Cursor::new(frame), &mut Vec::new()))
                .unwrap();
        }
        let mut input = Vec::new();
        let result = read_project_threads(
            &mut Transport::new(&mut input, receiver),
            &home,
            &project,
            None,
            None,
            false,
        );
        if accepted {
            assert_eq!(
                serde_json::to_value(result.unwrap()).unwrap(),
                json!({
                    "threads":[{"id":"fixture","name":"یادداشت"}],"hasMore":true,"nextCursor":"page-two"
                })
            );
        } else {
            assert_eq!(result.unwrap_err(), ProbeError::Scope);
        }
        let request: Value =
            serde_json::from_slice(input.split(|byte| *byte == b'\n').nth(2).unwrap()).unwrap();
        assert_eq!(
            request,
            json!({"id":2,"method":"thread/list","params":{
                "cwd":project,"limit":20,"cursor":null,"searchTerm":null,"sortKey":"updated_at",
                "sourceKinds":["cli","vscode","appServer","unknown"],"useStateDbOnly":true
            }})
        );
    }
}

#[test]
fn project_catalog_forwards_title_search_and_opaque_page_cursor() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let project = home.join("Project A");
    fs::create_dir(&project).unwrap();
    let frames = format!(
        "{}\n{}\n",
        initialize_reply(&home),
        json!({"id":2,"result":{"data":[{"id":"thread-1","name":"Build task","cwd":project,
            "preview":"SENSITIVE_FIXTURE"}],"nextCursor":"cursor-2"}})
    );
    let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
    for frame in frames.lines() {
        sender
            .send(read_frame(
                &mut Cursor::new(format!("{frame}\n")),
                &mut Vec::new(),
            ))
            .unwrap();
    }
    let mut input = Vec::new();
    let page = read_project_threads(
        &mut Transport::new(&mut input, receiver),
        &home,
        &project,
        Some("cursor-1"),
        Some("Build"),
        false,
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(page).unwrap(),
        json!({"threads":[{"id":"thread-1","name":"Build task"}],"hasMore":true,"nextCursor":"cursor-2"})
    );
    let request: Value =
        serde_json::from_slice(input.split(|byte| *byte == b'\n').nth(2).unwrap()).unwrap();
    assert_eq!(request["params"]["cursor"], "cursor-1");
    assert_eq!(request["params"]["searchTerm"], "Build");
    assert_eq!(request["params"]["sortKey"], "updated_at");
    assert_eq!(request["params"]["useStateDbOnly"], true);
    assert_eq!(request["params"]["sourceKinds"][0], "cli");
}

#[test]
fn native_catalog_requests_only_current_account_threads_and_requires_supported_server() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let project = home.join("Project A");
    fs::create_dir(&project).unwrap();
    let frames = format!(
        "{}\n{}\n",
        initialize_reply(&home),
        json!({"id":2,"result":{"data":[{"id":"thread-1","name":"Build task","cwd":project}],"nextCursor":null}})
    );
    let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
    for frame in frames.lines() {
        sender
            .send(read_frame(
                &mut Cursor::new(format!("{frame}\n")),
                &mut Vec::new(),
            ))
            .unwrap();
    }
    let mut input = Vec::new();
    let page = read_project_threads(
        &mut Transport::new(&mut input, receiver),
        &home,
        &project,
        None,
        None,
        true,
    )
    .unwrap();
    assert_eq!(page.threads.len(), 1);
    let request: Value =
        serde_json::from_slice(input.split(|byte| *byte == b'\n').nth(2).unwrap()).unwrap();
    assert_eq!(request["params"]["currentAccountOnly"], true);

    let mut old_server = initialize_reply(&home);
    old_server["result"]["userAgent"] = json!("codex_cli_rs/0.173.9");
    let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
    sender
        .send(read_frame(
            &mut Cursor::new(format!("{old_server}\n")),
            &mut Vec::new(),
        ))
        .unwrap();
    let mut input = Vec::new();
    assert_eq!(
        read_project_threads(
            &mut Transport::new(&mut input, receiver),
            &home,
            &project,
            None,
            None,
            true,
        )
        .unwrap_err(),
        ProbeError::Unsupported
    );
    assert_eq!(
        input
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .count(),
        2
    );
}

#[test]
fn project_catalog_rejects_unbounded_or_control_character_cursors_before_launch() {
    let long_cursor = "x".repeat(4097);
    for cursor in ["\n", long_cursor.as_str()] {
        assert_eq!(
            list_project_threads_page(
                Path::new("missing-codex.exe"),
                Path::new("missing-home"),
                Path::new("missing-project"),
                Some(cursor),
                None,
            )
            .unwrap_err(),
            ProbeError::Input
        );
    }
}

#[test]
#[ignore = "requires an official native Codex executable specified in CODEX_STUDIO_TEST_EXE"]
fn official_project_catalog_in_an_empty_home() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    profile_vault::private_dir(&home).unwrap();
    let project = temp.path().join("پروژهٔ آزمایشی");
    fs::create_dir(&project).unwrap();
    let catalog = list_project_threads(&exe, &home, &project).unwrap();
    assert!(catalog.threads.is_empty() && !catalog.has_more);
    assert!(!home.join("auth.json").exists());
}

fn exchange(home: &Path, frames: &[u8]) -> (Vec<Value>, Result<(), ProbeError>) {
    exchange_probe(home, frames, false)
}

fn exchange_probe(
    home: &Path,
    frames: &[u8],
    check_catalog: bool,
) -> (Vec<Value>, Result<(), ProbeError>) {
    let (sender, receiver) = mpsc::sync_channel(QUEUE_DEPTH);
    let mut fragmented = BufReader::with_capacity(2, Cursor::new(frames));
    let mut line = Vec::new();
    while !fragmented.fill_buf().unwrap().is_empty() {
        sender
            .try_send(read_frame(&mut fragmented, &mut line))
            .ok()
            .unwrap();
    }
    drop(sender);
    let mut input = Vec::new();
    let result = verify_server(
        &mut Transport::new(&mut input, receiver),
        home,
        check_catalog,
    );
    let messages = input
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect();
    (messages, result)
}

#[test]
fn fake_server_interleaves_notification_and_fragmented_utf8_reply() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let reply = initialize_reply(&home);
    let frames = format!("{{\"method\":\"future/event\",\"params\":{{}}}}\r\n{reply}\n");
    let (input, result) = exchange(&home, frames.as_bytes());
    assert_eq!(result, Ok(()));
    assert_eq!(input[0]["id"], 1);
    assert_eq!(input[0]["method"], "initialize");
    assert_eq!(
        input[0]["params"]["clientInfo"]["name"],
        "webtanan_codex_studio"
    );
    assert_eq!(
        input[0]["params"]["clientInfo"]["title"],
        "Webtanan Codex Studio"
    );
    assert_eq!(input[1], json!({"method":"initialized"}));
    assert_eq!(input.len(), 2);
}

#[test]
fn fake_server_requests_are_never_acknowledged() {
    let frames = b"{\"id\":2,\"method\":\"item/commandExecution/requestApproval\"}\n";
    let (input, result) = exchange(Path::new("unused"), frames);
    assert_eq!(result, Err(ProbeError::ServerRequest));
    assert_eq!(input.len(), 1);
}

#[test]
fn unknown_id_and_wrong_home_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let frames = format!("{}\n", initialize_reply(Path::new("relative")));
    assert_eq!(exchange(&home, frames.as_bytes()).1, Err(ProbeError::Scope));
    let mut reply = initialize_reply(&home);
    reply["id"] = json!(2);
    let frames = format!("{reply}\n");
    assert_eq!(
        exchange(&home, frames.as_bytes()).1,
        Err(ProbeError::Protocol)
    );
}

#[test]
fn frames_reject_malformed_oversized_and_unterminated_input() {
    for frame in [
        b"not-json\n".to_vec(),
        b"{\"id\":1}".to_vec(),
        b"{\"id\":2,\"id\":1,\"result\":{}}\n".to_vec(),
        b"{\"method\":\"notice\",\"id\":null}\n".to_vec(),
        vec![b' '; MAX_FRAME + 1],
    ] {
        assert!(matches!(
            read_frame(&mut Cursor::new(frame), &mut Vec::new()),
            Err(ProbeError::Protocol)
        ));
    }
}

#[test]
fn errors_report_no_server_payload() {
    let frame = b"{\"id\":1,\"error\":{\"code\":-32602,\"message\":\"SENSITIVE_FIXTURE\"}}\n";
    let (_, result) = exchange(Path::new("unused"), frame);
    let error = result.unwrap_err();
    assert_eq!(error, ProbeError::Rejected);
    assert!(!error.to_string().contains("SENSITIVE_FIXTURE"));
}

#[test]
fn initialization_has_a_deadline_and_distinguishes_eof() {
    let (_sender, receiver) = mpsc::sync_channel(1);
    let mut transport = Transport::new(Vec::new(), receiver);
    let result = transport.request::<Value>("initialize", json!({}), Duration::ZERO);
    assert_eq!(result, Err(ProbeError::Timeout));
    assert!(matches!(
        read_frame(&mut Cursor::new(b""), &mut Vec::new()),
        Err(ProbeError::Disconnected)
    ));
}

#[test]
fn session_catalog_uses_a_second_id_and_distinguishes_unsupported_methods() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let init = initialize_reply(&home);
    let frames = format!("{init}\n{{\"id\":2,\"result\":{{\"data\":[],\"nextCursor\":null}}}}\n");
    let (input, result) = exchange_probe(&home, frames.as_bytes(), true);
    assert_eq!(result, Ok(()));
    assert_eq!(input[1], json!({"method":"initialized"}));
    assert_eq!(
        input[2],
        json!({"id":2,"method":"thread/list","params":{"limit":1}})
    );
    let frames =
        format!("{init}\n{{\"id\":2,\"error\":{{\"code\":-32601,\"message\":\"unavailable\"}}}}\n");
    assert_eq!(
        exchange_probe(&home, frames.as_bytes(), true).1,
        Err(ProbeError::Unsupported)
    );
}

#[test]
fn duplicate_responses_and_unexpected_catalog_data_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let init = initialize_reply(&home);
    let frames = format!("{init}\n{init}\n");
    assert_eq!(
        exchange_probe(&home, frames.as_bytes(), true).1,
        Err(ProbeError::Protocol)
    );
    let frames =
        format!("{init}\n{{\"id\":2,\"result\":{{\"data\":[{{\"id\":\"another-scope\"}}]}}}}\n");
    assert_eq!(
        exchange_probe(&home, frames.as_bytes(), true).1,
        Err(ProbeError::Scope)
    );
}

#[cfg(windows)]
#[test]
fn same_project_resolves_short_windows_path_aliases() {
    use std::{
        ffi::OsString,
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    let temp = tempfile::tempdir().unwrap();
    let long = fs::canonicalize(temp.path()).unwrap();
    let wide: Vec<u16> = long.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0u16; 32_768];
    let length =
        unsafe { GetShortPathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
    assert!(length > 0 && (length as usize) < buffer.len());

    let short = PathBuf::from(OsString::from_wide(&buffer[..length as usize]));
    assert!(short.is_dir());
    assert!(same_project(&short, &long));
    assert!(!same_project(Path::new("relative-project"), &long));
}

#[cfg(windows)]
#[test]
fn catalog_round_trip_runs_through_a_fake_windows_child_process() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let system_root = std::env::var_os("SystemRoot").unwrap();
    let shell = Path::new(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let comspec = Path::new(&system_root).join("System32/cmd.exe");
    let mut fake = Command::new(shell);
    fake.env_clear()
        .env("SystemRoot", &system_root)
        .env("WINDIR", &system_root)
        .env("ComSpec", comspec)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("TEMP", &home)
        .env("TMP", &home)
        .env("CODEX_HOME", &home)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"
                $request = [Console]::ReadLine() | ConvertFrom-Json
                if ($request.method -ne 'initialize' -or $request.id -ne 1) { exit 1 }
                $reply = @{id=$request.id; result=@{
                    codexHome=$env:CODEX_HOME; platformFamily='windows'
                    platformOs='windows'; userAgent='synthetic'
                }}
                [Console]::WriteLine(($reply | ConvertTo-Json -Compress))
                $ready = [Console]::ReadLine() | ConvertFrom-Json
                if ($ready.method -ne 'initialized') { exit 2 }
                $list = [Console]::ReadLine() | ConvertFrom-Json
                if ($list.id -ne 2 -or $list.method -ne 'thread/list' -or $list.params.limit -ne 1) { exit 3 }
                $reply = @{id=$list.id; result=@{data=@(); nextCursor=$null}}
                [Console]::WriteLine(($reply | ConvertTo-Json -Compress))
            "#,
        ]);
    assert_eq!(
        run_probe_with_startup_timeout(fake, &home, true, Duration::from_secs(60)),
        Ok(())
    );
}
