use super::*;
use std::io::Cursor;

fn initialize_reply(home: &Path) -> Value {
    json!({
        "id": INITIALIZE_ID,
        "result": {
            "codexHome": home,
            "platformFamily": "windows",
            "platformOs": "windows",
            "userAgent": "Codex آزمایشی",
            "futureField": true
        }
    })
}

fn exchange(home: &Path, frames: &[u8]) -> (Vec<Value>, Result<(), ProbeError>) {
    let (sender, receiver) = mpsc::sync_channel(1);
    let fragmented = BufReader::with_capacity(2, Cursor::new(frames));
    sender.send(read_initialize(fragmented)).unwrap();
    let mut input = Vec::new();
    let result = handshake(&mut input, &receiver, home, TIMEOUT);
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
    assert_eq!(input[0]["id"], INITIALIZE_ID);
    assert_eq!(input[0]["method"], "initialize");
    assert_eq!(
        input[0]["params"]["clientInfo"]["name"],
        "webtanan_codex_studio"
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
        vec![b' '; MAX_FRAME + 1],
    ] {
        assert!(matches!(
            read_initialize(Cursor::new(frame)),
            Err(ProbeError::Protocol)
        ));
    }
}

#[test]
fn errors_report_no_server_payload() {
    let frame = b"{\"id\":1,\"error\":{\"message\":\"SENSITIVE_FIXTURE\"}}\n";
    let (_, result) = exchange(Path::new("unused"), frame);
    let error = result.unwrap_err();
    assert_eq!(error, ProbeError::Rejected);
    assert!(!error.to_string().contains("SENSITIVE_FIXTURE"));
}

#[test]
fn initialization_has_a_deadline_and_distinguishes_eof() {
    let (_sender, receiver) = mpsc::sync_channel(1);
    let result = handshake(
        &mut Vec::new(),
        &receiver,
        Path::new("unused"),
        Duration::ZERO,
    );
    assert_eq!(result, Err(ProbeError::Timeout));
    assert!(matches!(
        read_initialize(Cursor::new(b"")),
        Err(ProbeError::Disconnected)
    ));
}

#[cfg(windows)]
#[test]
fn handshake_runs_through_a_fake_windows_child_process() {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let root = std::env::var_os("SystemRoot").unwrap();
    let shell = Path::new(&root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut fake = Command::new(shell);
    fake.env_clear()
        .env("SystemRoot", root)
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
                [void][Console]::ReadLine()
            "#,
        ]);
    assert_eq!(run_probe(fake, &home), Ok(()));
}
