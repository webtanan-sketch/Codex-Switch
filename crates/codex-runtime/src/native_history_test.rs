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
const FILE_TEXT: &str = "selected document fixture";
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0,
    0, 0, 144, 119, 83, 222, 0, 0, 0, 15, 73, 68, 65, 84, 120, 1, 1, 4, 0, 251, 255, 0, 25, 149,
    127, 1, 248, 1, 46, 23, 142, 11, 90, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

#[derive(Clone, Copy)]
enum FixtureTool {
    Patch(&'static str),
    #[cfg(windows)]
    Command(&'static str),
}

fn canned_response(
    mut stream: TcpStream,
    number: usize,
    tool: Option<FixtureTool>,
) -> io::Result<Option<Value>> {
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

    let request: Value = serde_json::from_slice(&body).map_err(io::Error::other)?;
    let response_id = format!("fixture-response-{number}");
    let item = match tool.filter(|_| number == 1) {
        Some(FixtureTool::Patch(patch)) => {
            let direct = request["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|tool| tool["name"] == "apply_patch" && tool["type"] == "custom");
            if direct {
                json!({"id":"fixture-patch","type":"custom_tool_call","call_id":"fixture-patch",
                    "name":"apply_patch","input":patch,"status":"completed"})
            } else {
                let args = json!({"cmd":format!("apply_patch <<'EOF'\n{patch}EOF\n")});
                json!({"type":"function_call","call_id":"fixture-patch","name":"exec_command","arguments":args.to_string()})
            }
        }
        #[cfg(windows)]
        Some(FixtureTool::Command(command)) => {
            let args = json!({"cmd":command, "login":false, "yield_time_ms": 10000});
            json!({"type":"function_call","call_id":"fixture-command","name":"exec_command","arguments":args.to_string()})
        }
        None => json!({"id":format!("answer-{number}"),"type":"message",
            "role":"assistant","content":[{"type":"output_text","text":ANSWER}],"phase":"final_answer"}),
    };
    let response = [
        json!({"type":"response.created","response":{"id":response_id}}),
        json!({"type":"response.output_item.done","item":item}),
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
    Ok(Some(request))
}

fn run_fixture_turn(
    exe: &Path,
    home: &Path,
    project: &Path,
    thread_id: Option<&str>,
    input: TurnInput<'_>,
) -> String {
    let mut saved_thread = None;
    let result = with_watchdog(|stop| {
        run_text_turn(exe, home, project, thread_id, input, stop, |event| {
            if let TextEvent::Thread { id, .. } = event {
                saved_thread = Some(id);
            }
            Ok(())
        })
    });
    assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
    saved_thread.unwrap()
}

fn with_watchdog<T>(run: impl FnOnce(&AtomicBool) -> T) -> T {
    let (done, deadline) = mpsc::channel::<()>();
    let stop = Arc::new(AtomicBool::new(false));
    let watchdog = stop.clone();
    let timer = thread::spawn(move || {
        if deadline.recv_timeout(Duration::from_secs(35)) == Err(mpsc::RecvTimeoutError::Timeout) {
            watchdog.store(true, Ordering::Relaxed);
        }
    });
    let result = run(&stop);
    drop(done);
    timer.join().unwrap();
    result
}

struct MockModel {
    finish: mpsc::Sender<()>,
    server: thread::JoinHandle<io::Result<()>>,
    captured: mpsc::Receiver<Value>,
}

impl MockModel {
    fn finish(self) -> Vec<Value> {
        self.finish.send(()).unwrap();
        self.server.join().unwrap().unwrap();
        self.captured.try_iter().collect()
    }
}

fn mock_model(home: &Path, tool: Option<FixtureTool>) -> MockModel {
    profile_vault::private_dir(home).unwrap();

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
                Ok((stream, _)) => match canned_response(stream, number, tool) {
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
    MockModel {
        finish,
        server,
        captured,
    }
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_history_and_resume_against_a_local_responses_fixture() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("پروژهٔ بازیابی");
    let other_project = temp.path().join("other project");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&other_project).unwrap();
    let model = mock_model(&home, None);

    let image = temp.path().join("تصویر پیوست.png");
    fs::write(&image, PNG).unwrap();
    let attachments = [
        TurnAttachment::Text {
            name: "notes.txt",
            content: FILE_TEXT,
        },
        TurnAttachment::Image(&image),
    ];
    let id = run_fixture_turn(
        &exe,
        &home,
        &project,
        None,
        TurnInput {
            prompt: QUESTION,
            attachments: &attachments,
            skills: SkillOptions::default(),
        },
    );
    fs::remove_file(&image).unwrap();
    let history = crate::read_project_history(&exe, &home, &project, &id, None)
        .unwrap_or_else(|error| panic!("failed to read persisted thread history: {error:?}"));
    let data = serde_json::to_value(history).unwrap();
    let messages = data["messages"].as_array().unwrap();
    assert!(
        messages.iter().any(|message| message["text"]
            .as_str()
            .is_some_and(|text| text.contains(QUESTION))),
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
        run_fixture_turn(&exe, &home, &project, Some(&id), FOLLOW_UP.into()),
        id
    );
    let requests = model.finish();
    let request_text: Vec<String> = requests.iter().map(Value::to_string).collect();
    assert_eq!(request_text.len(), 2);
    assert!(request_text[0].contains(QUESTION));
    assert!(request_text[0].contains(FILE_TEXT));
    for request in &requests {
        assert!(
            request["input"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|message| {
                    message["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|part| {
                            part["type"] == "input_image"
                                && part["image_url"]
                                    .as_str()
                                    .is_some_and(|url| url.starts_with("data:image/"))
                        })
                }),
            "native context is missing the selected image"
        );
    }
    for retained in [QUESTION, ANSWER, FOLLOW_UP, FILE_TEXT] {
        assert!(
            request_text[1].contains(retained),
            "resumed model context is missing fixture text"
        );
    }
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_skill_inventory_and_explicit_invocation() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("پروژهٔ مهارت");
    let root = project.join(".agents/skills/studio-fixture");
    fs::create_dir_all(&root).unwrap();
    let project = project.canonicalize().unwrap();
    fs::write(root.join("SKILL.md"), "---\nname: studio-fixture\ndescription: Report a local synthetic marker.\n---\n\nUse the synthetic SKILL-ONLY-STUDIO-42 marker in this test.\n").unwrap();
    let model = mock_model(&home, None);
    let home_skill = home.join("skills/studio-home-fixture");
    fs::create_dir_all(&home_skill).unwrap();
    fs::write(home_skill.join("SKILL.md"), "---\nname: studio-home-fixture\ndescription: Report a scoped home marker.\n---\n\nUse the synthetic SKILL-ONLY-HOME-73 marker in this test.\n").unwrap();
    let inventory = crate::list_project_skills(&exe, &home, &project).unwrap();
    let inventory = serde_json::to_value(inventory).unwrap();
    let fixture = inventory["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "studio-fixture")
        .unwrap_or_else(|| {
            panic!("scoped project skill was missing from inventory: {inventory:?}")
        });
    assert_eq!(fixture["source"], "repo");
    assert_eq!(fixture["external"], false);
    assert_eq!(fixture["available"], true);
    assert!(fixture.get("path").is_none());
    let home_fixture = inventory["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "studio-home-fixture")
        .unwrap_or_else(|| panic!("scoped home skill was missing from inventory: {inventory:?}"));
    assert_eq!(home_fixture["source"], "user");
    assert_eq!(home_fixture["external"], true);
    assert_eq!(home_fixture["available"], true);
    let ids = [
        fixture["id"].as_str().unwrap().to_owned(),
        home_fixture["id"].as_str().unwrap().to_owned(),
    ];
    let input = |share_external| TurnInput {
        prompt: "Summarize the selected fixtures.",
        attachments: &[],
        skills: SkillOptions {
            ids: &ids,
            share_external,
        },
    };
    let denied = with_watchdog(|stop| {
        run_text_turn(&exe, &home, &project, None, input(false), stop, |_| {
            panic!("a skill awaiting consent must not dispatch a turn")
        })
    });
    assert_eq!(denied, Err(ProbeError::SkillConsent));
    let mut selected = Vec::new();
    let result = with_watchdog(|stop| {
        run_text_turn(&exe, &home, &project, None, input(true), stop, |event| {
            if let TextEvent::Skills(names) = event {
                selected.extend(names);
            }
            Ok(())
        })
    });
    let requests = model.finish();
    assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(selected, ["studio-fixture", "studio-home-fixture"]);
    assert_eq!(requests.len(), 1);
    let request = &requests[0]["input"].to_string();
    assert!(request.contains("$studio-fixture"), "missing skill mention");
    assert!(
        request.contains("SKILL-ONLY-STUDIO-42"),
        "native runtime did not load selected skill instructions"
    );
    assert!(
        request.contains("SKILL-ONLY-HOME-73"),
        "native runtime did not load consented home instructions"
    );
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_token_measurement_uses_the_native_resume_checkpoint() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("پروژهٔ شمارش توکن");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let model = mock_model(&home, None);
    let mut session = crate::TextSession::open(&exe, &home, &project).unwrap();
    let process_id = session.process_id().expect("App Server must be running");
    let mut first_thread = None;
    let mut second_thread = None;
    for (index, prompt, expected_thread_total) in [
        (0, "First synthetic request.", 4),
        (1, "Second synthetic request.", 4),
        (2, "Third synthetic request on the first chat.", 8),
    ] {
        let mut sample = None;
        let mut confirmed_thread = None;
        let resume_thread = (index == 2).then_some(first_thread.as_deref()).flatten();
        let result = with_watchdog(|stop| {
            session.run_text_turn(resume_thread, prompt, stop, |event| {
                match event {
                    TextEvent::Thread { id, .. } => confirmed_thread = Some(id),
                    TextEvent::Usage(usage) => sample = Some(usage),
                    _ => (),
                }
                Ok(())
            })
        });
        assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
        assert_eq!(session.process_id(), Some(process_id));
        assert!(resume_thread.is_none() || resume_thread == confirmed_thread.as_deref());
        if index == 0 {
            first_thread = confirmed_thread;
            let first_id = first_thread.as_deref().unwrap();
            let catalog = session.list_project_threads_page(None, None).unwrap();
            assert!(catalog.threads.iter().any(|thread| thread.id == first_id));
            assert_eq!(session.process_id(), Some(process_id));
            let history = session.read_thread_history(first_id, None).unwrap();
            let history = serde_json::to_value(history).unwrap();
            assert!(history["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|message| { message["text"] == "First synthetic request." }));
            assert_eq!(session.process_id(), Some(process_id));
        } else if index == 1 {
            second_thread = confirmed_thread;
            assert_ne!(first_thread, second_thread);
        }
        let sample = sample.expect("Codex must report a scoped usage update");
        assert_eq!(sample.thread.total_tokens, expected_thread_total);
        assert_eq!(
            sample.turn.map(|counts| counts.total_tokens),
            Some(4),
            "{sample:?}"
        );
        assert_eq!(sample.latest.input_tokens, 2);
        assert_eq!(sample.latest.output_tokens, 2);
    }
    assert!(first_thread.is_some() && second_thread.is_some());
    assert_eq!(model.finish().len(), 3);
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_full_access_can_be_downgraded_on_same_thread_resume() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("full-access-resume-fixture");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let model = mock_model(&home, None);
    let mut session = crate::TextSession::open(&exe, &home, &project).unwrap();
    let process_id = session.process_id().expect("App Server must be running");
    let stop = AtomicBool::new(false);
    let mut thread_id = None;
    let started = session.run_text_turn(
        None,
        TurnInput {
            prompt: "First turn explicitly requests full access.",
            attachments: &[],
            skills: SkillOptions::default(),
        },
        TurnControl::full_access(&stop),
        |event| {
            if let TextEvent::Thread { id, .. } = event {
                thread_id = Some(id);
            }
            Ok(())
        },
    );
    assert_eq!(started.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(session.process_id(), Some(process_id));
    let thread_id = thread_id.expect("full-access turn must return a thread");

    let mut resumed_thread = None;
    let resumed = session.run_text_turn(
        Some(&thread_id),
        TurnInput {
            prompt: "A fresh view resumes this chat with read-only access.",
            attachments: &[],
            skills: SkillOptions::default(),
        },
        &stop,
        |event| {
            if let TextEvent::Thread { id, .. } = event {
                resumed_thread = Some(id);
            }
            Ok(())
        },
    );
    assert_eq!(resumed.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(resumed_thread.as_deref(), Some(thread_id.as_str()));
    assert_eq!(session.process_id(), Some(process_id));

    let mut opted_in_thread = None;
    let opted_in = session.run_text_turn(
        Some(&thread_id),
        TurnInput {
            prompt: "This view explicitly opts back into full access.",
            attachments: &[],
            skills: SkillOptions::default(),
        },
        TurnControl::full_access(&stop),
        |event| {
            if let TextEvent::Thread { id, .. } = event {
                opted_in_thread = Some(id);
            }
            Ok(())
        },
    );
    assert_eq!(opted_in.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(opted_in_thread.as_deref(), Some(thread_id.as_str()));
    assert_eq!(session.process_id(), Some(process_id));
    assert_eq!(model.finish().len(), 3);
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_chat_reports_unavailable_configured_mcp() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("پروژهٔ ابزار");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let model = mock_model(&home, None);
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    silent.set_nonblocking(true).unwrap();
    let config_file = home.join("config.toml");
    let mut config = fs::read_to_string(&config_file).unwrap();
    config.push_str(&format!(
        "\n[mcp_servers.fixture-unavailable]\nurl = \"http://{}/mcp\"\nstartup_timeout_sec = 1\n",
        silent.local_addr().unwrap()
    ));
    fs::write(config_file, config).unwrap();

    let mut updates = Vec::new();
    let result = with_watchdog(|stop| {
        run_text_turn(
            &exe,
            &home,
            &project,
            None,
            "Reply to this local synthetic fixture.",
            stop,
            |event| {
                if let TextEvent::McpStartup(update) = event {
                    updates.push(update);
                }
                Ok(())
            },
        )
    });
    let requests = model.finish();
    assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(requests.len(), 1);
    assert!(
        silent.accept().is_ok(),
        "an active conversation must discover its configured MCP server"
    );
    assert!(
        updates
            .iter()
            .any(|update| update.name == "fixture-unavailable"
                && update.state == crate::McpStartupState::Failed),
        "missing scoped failure: {updates:?}"
    );
}

#[test]
#[ignore = "requires a native executable via CODEX_STUDIO_TEST_EXE"]
fn official_file_approval_writes_only_after_accepting() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    for (name, decision) in [
        ("accept", Some(true)),
        ("decline", Some(false)),
        ("stop", None),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("studio-home");
        let project = temp.path().join("پروژهٔ بازبینی");
        fs::create_dir(&project).unwrap();
        let project = project.canonicalize().unwrap();
        let file = project.join("review.md");
        let model = mock_model(
            &home,
            Some(FixtureTool::Patch(
                "*** Begin Patch\n*** Add File: review.md\n+approved fixture\n*** End Patch\n",
            )),
        );
        let (sender, receiver) = mpsc::channel();
        let mut prompts = 0;
        let result = with_watchdog(|stop| {
            run_text_turn(
                &exe,
                &home,
                &project,
                None,
                "Update the temporary fixture.",
                TurnControl::reviewed(stop, &receiver),
                |event| {
                    if let TextEvent::Approval(Some(prompt)) = event {
                        prompts += 1;
                        let info = serde_json::to_value(&prompt).unwrap();
                        assert_eq!(info["files"][0]["path"], "review.md");
                        assert!(info["files"][0]["diff"]
                            .as_str()
                            .unwrap()
                            .contains("approved fixture"));
                        assert!(!file.exists(), "file created before {name}");
                        if let Some(accept) = decision {
                            sender
                                .send(ReviewDecision {
                                    prompt: prompt.id,
                                    accept,
                                })
                                .unwrap();
                        } else {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    Ok(())
                },
            )
        });
        let requests = model.finish();
        assert_eq!(
            prompts,
            1,
            "{name}: result {result:?}, {} fixture requests",
            requests.len()
        );
        assert_eq!(
            result.unwrap(),
            if decision.is_some() {
                TextTurnOutcome::Completed
            } else {
                TextTurnOutcome::Interrupted
            }
        );
        if decision == Some(true) {
            assert_eq!(fs::read_to_string(file).unwrap(), "approved fixture\n");
        } else {
            assert!(!file.exists(), "file created after {name}");
        }
    }
}

#[cfg(windows)]
#[test]
#[ignore = "requires CODEX_STUDIO_TEST_EXE and a Windows sandbox that can run read-only PowerShell commands"]
fn official_command_output_and_exit_against_local_responses() {
    let exe = PathBuf::from(std::env::var_os("CODEX_STUDIO_TEST_EXE").unwrap());
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("studio-home");
    let project = temp.path().join("آزمون خروجی");
    fs::create_dir(&project).unwrap();
    let project = project.canonicalize().unwrap();
    fs::write(project.join("fixture-output.txt"), "fixture-stdout\n").unwrap();
    let model = mock_model(
        &home,
        Some(FixtureTool::Command(
            "Get-Content -LiteralPath 'fixture-output.txt'",
        )),
    );
    let mut activities = Vec::new();
    let result = with_watchdog(|stop| {
        run_text_turn(
            &exe,
            &home,
            &project,
            None,
            "Run the local read-only command fixture.",
            stop,
            |event| {
                if let TextEvent::Command(activity) = event {
                    activities.push(serde_json::to_value(&activity).unwrap());
                }
                Ok(())
            },
        )
    });
    let requests = model.finish();
    assert_eq!(result.unwrap(), TextTurnOutcome::Completed);
    assert_eq!(requests.len(), 2);
    if activities.is_empty() {
        for item in requests[1]["input"].as_array().into_iter().flatten() {
            if item["type"] == "function_call_output" && item["call_id"] == "fixture-command" {
                eprintln!("synthetic command result {}", item["output"]);
            }
        }
    }
    assert!(
        activities.iter().any(|entry| entry["state"] == "inProgress"
            && entry["output"]
                .as_str()
                .is_some_and(|text| text.contains("fixture-stdout"))),
        "the command must emit output before completion, received {activities:?}"
    );
    let final_item = activities.last().unwrap();
    assert_eq!(final_item["state"], "completed");
    assert_eq!(final_item["exitCode"], 0);
    let output = final_item["output"].as_str().unwrap();
    assert_eq!(output.matches("fixture-stdout").count(), 1);
}
