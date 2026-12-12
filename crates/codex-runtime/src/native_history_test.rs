use super::*;
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    net::{TcpListener, TcpStream},
    sync::{mpsc, Arc},
    thread,
};

const QUESTION: &str = "پیام آزمایشی";
const ANSWER: &str = "پاسخ آزمایشی";
const FOLLOW_UP: &str = "پرسش دوم";

fn canned_response(mut stream: TcpStream, number: usize) -> io::Result<Option<Value>> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(&mut stream);
    let mut start = String::new();
    if reader.read_line(&mut start)? == 0 {
        return Ok(None);
    }
    let mut parts = start.split_ascii_whitespace();
    let method = parts.next();
    let path = parts.next().and_then(|path| path.split('?').next());
    let mut length: usize = 0;
    for line in reader.by_ref().lines().take(80) {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().map_err(io::Error::other)?;
            }
        }
    }
    if length > 1024 * 1024 {
        return Err(io::Error::other("oversized local fixture request"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    if method == Some("GET") && path == Some("/v1/responses") {
        eprintln!("local Responses fixture: WebSocket fallback");
        write!(
            stream,
            "HTTP/1.1 426 Upgrade Required\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
        )?;
        return Ok(None);
    }
    if method != Some("POST") || path != Some("/v1/responses") {
        eprintln!("local Responses fixture: auxiliary request");
        let data = r#"{"models":[],"data":[]}"#;
        write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}", data.len())?;
        return Ok(None);
    }
    eprintln!("local Responses fixture: HTTP stream {number}");

    let response_id = format!("fixture-response-{number}");
    let response = [
        json!({"type":"response.created","response":{"id":response_id}}),
        json!({"type":"response.output_item.done","item":{"id":format!("answer-{number}"),"type":"message",
            "role":"assistant","content":[{"type":"output_text","text":ANSWER}],"phase":"final_answer"}}),
        json!({"type":"response.completed","response":{"id":response_id,"usage":{
            "input_tokens":2,"output_tokens":2,"total_tokens":4,
            "input_tokens_details":null,"output_tokens_details":null
        }}}),
    ];
    let events = response
        .into_iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect::<String>();
    write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{events}", events.len())?;
    Ok(Some(
        serde_json::from_slice(&body).map_err(io::Error::other)?,
    ))
}

fn run_fixture_turn(
    exe: &Path,
    home: &Path,
    project: &Path,
    thread_id: Option<&str>,
    text: &str,
) -> String {
    let mut saved_thread = None;
    let (done, deadline) = mpsc::channel::<()>();
    let stop = Arc::new(AtomicBool::new(false));
    let watchdog = stop.clone();
    let timer = thread::spawn(move || {
        if deadline.recv_timeout(Duration::from_secs(30)).is_err() {
            watchdog.store(true, Ordering::Relaxed);
        }
    });
    let result = run_text_turn(exe, home, project, thread_id, text, &stop, |event| {
        if let TextEvent::Thread { id, .. } = event {
            saved_thread = Some(id);
        }
        Ok(())
    });
    let _ = done.send(());
    timer.join().unwrap();
    assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
    saved_thread.unwrap()
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_history_and_resume_against_a_local_responses_fixture() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("پروژهٔ بازیابی");
    let other_project = temp.path().join("other project");
    profile_vault::private_dir(&home).unwrap();
    fs::create_dir(&project).unwrap();
    fs::create_dir(&other_project).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    fs::write(
        home.join("config.toml"),
        format!("openai_base_url = \"http://127.0.0.1:{port}/v1\"\nmodel = \"gpt-5.4\"\n[features]\napi_key_model_discovery = false\n"),
    )
    .unwrap();
    fs::write(
        home.join("auth.json"),
        br#"{"OPENAI_API_KEY":"fixture-only"}"#,
    )
    .unwrap();
    let (requests, captured) = mpsc::channel();
    let (finish, done) = mpsc::channel::<()>();
    let server = thread::spawn(move || -> io::Result<()> {
        let mut number = 1;
        while let Err(mpsc::TryRecvError::Empty) = done.try_recv() {
            match listener.accept() {
                Ok((stream, _)) => match canned_response(stream, number) {
                    Ok(Some(request)) => {
                        requests.send(request).map_err(io::Error::other)?;
                        number += 1;
                    }
                    Ok(None) => (),
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::ConnectionReset
                                | io::ErrorKind::ConnectionAborted
                                | io::ErrorKind::BrokenPipe
                                | io::ErrorKind::TimedOut
                                | io::ErrorKind::WouldBlock
                                | io::ErrorKind::UnexpectedEof
                        ) => {}
                    Err(error) => {
                        eprintln!("local Responses fixture failed: {}", error.kind());
                        return Err(error);
                    }
                },
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(15))
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    });

    let id = run_fixture_turn(&exe, &home, &project, None, QUESTION);
    let history = crate::read_project_history(&exe, &home, &project, &id, None).unwrap();
    let data = serde_json::to_value(history).unwrap();
    let messages = data["messages"].as_array().unwrap();
    assert!(
        messages.iter().any(|message| message["text"] == QUESTION),
        "missing persisted user message"
    );
    assert!(
        messages.iter().any(|message| message["text"] == ANSWER),
        "missing persisted assistant message"
    );
    assert_eq!(
        crate::read_project_history(&exe, &home, &other_project, &id, None).unwrap_err(),
        ProbeError::Scope
    );
    assert_eq!(
        run_fixture_turn(&exe, &home, &project, Some(&id), FOLLOW_UP),
        id
    );
    finish.send(()).unwrap();
    server.join().unwrap().unwrap();

    let request_text: Vec<String> = captured
        .try_iter()
        .map(|request| request.to_string())
        .collect();
    assert_eq!(request_text.len(), 2);
    assert!(request_text[0].contains(QUESTION));
    for retained in [QUESTION, ANSWER, FOLLOW_UP] {
        assert!(
            request_text[1].contains(retained),
            "resumed model context is missing fixture text"
        );
    }
}
