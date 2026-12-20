use super::tests::{completed, frames, turn_reply};
use super::*;
use std::fs;

fn started(path: &Path) -> Value {
    json!({"method":"item/started","params":{"threadId":"fixture-thread","turnId":"fixture-turn",
        "item":{"id":"fixture-patch","type":"fileChange","status":"inProgress",
            "changes":[{"path":path,"kind":{"type":"add"},"diff":"exact preview"}]}}})
}

fn request(id: &Value, method: &str, grant_root: Value) -> Value {
    json!({"id":id,"method":method,"params":{"threadId":"fixture-thread","turnId":"fixture-turn",
        "itemId":"fixture-patch","grantRoot":grant_root}})
}

fn command_request(id: &Value, command: &str, cwd: &Path) -> Value {
    json!({"id":id,"method":"item/commandExecution/requestApproval","params":{
        "threadId":"fixture-thread","turnId":"fixture-turn","itemId":"fixture-command",
        "kind":"command","command":command,"cwd":cwd.to_string_lossy(),"reason":"Run the requested test"
    }})
}

const FILE_APPROVAL: &str = "item/fileChange/requestApproval";

fn sent(input: &[u8]) -> Vec<Value> {
    std::str::from_utf8(input)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn command_approval_shows_scoped_command_and_accepts_only_the_explicit_one_time_choice() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let source = root.join("src");
    fs::create_dir_all(&source).unwrap();
    let root = root.canonicalize().unwrap();
    let source = source.canonicalize().unwrap();

    for (wire, accept) in [(json!(11), true), (json!("12"), false)] {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                command_request(&wire, "python -m pytest", &source),
                completed("completed", Value::Null),
            ],
        );
        let (sender, receiver) = mpsc::channel();
        run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            TurnControl::reviewed(&AtomicBool::new(false), &receiver),
            UsageTracker::new(false, None, None),
            &mut |event| {
                if let TextEvent::Approval(Some(prompt)) = event {
                    let value = serde_json::to_value(&prompt).unwrap();
                    assert_eq!(value["kind"], "command");
                    assert_eq!(value["command"], "python -m pytest");
                    assert_eq!(value["cwd"], "src");
                    assert_eq!(value["reason"], "Run the requested test");
                    assert!(value["files"].as_array().unwrap().is_empty());
                    sender
                        .send(ReviewDecision {
                            prompt: prompt.id,
                            accept,
                        })
                        .unwrap();
                }
                Ok(())
            },
        )
        .unwrap();
        drop(connection);
        let output = sent(&input);
        assert_eq!(
            output[1],
            json!({"id":wire,"result":{"decision":if accept {"accept"} else {"decline"}}})
        );
    }
}

#[test]
fn unsafe_or_out_of_scope_command_approvals_are_declined_without_a_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let outside = temp.path().canonicalize().unwrap();
    let escaped = root.join("..").join("outside");
    fs::create_dir(temp.path().join("outside")).unwrap();

    for request in [
        command_request(&json!(21), "python -m pytest", &outside),
        command_request(&json!(22), "python -m pytest", &escaped),
        command_request(&json!(23), "echo access_token=concealed-value", &root),
    ] {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                request,
                completed("completed", Value::Null),
            ],
        );
        run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            TurnControl::reviewed(&AtomicBool::new(false), &mpsc::channel().1),
            UsageTracker::new(false, None, None),
            &mut |event| {
                assert!(!matches!(event, TextEvent::Approval(Some(_))));
                Ok(())
            },
        )
        .unwrap();
        drop(connection);
        assert_eq!(sent(&input)[1]["result"]["decision"], "decline");
    }
}

#[test]
fn command_working_directory_is_rechecked_before_approving() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    let source = root.join("src");
    fs::create_dir_all(&source).unwrap();
    let root = root.canonicalize().unwrap();
    let source = source.canonicalize().unwrap();
    let mut input = Vec::new();
    let mut connection = frames(
        &mut input,
        &[
            turn_reply("inProgress"),
            command_request(&json!(31), "python -m pytest", &source),
            completed("completed", Value::Null),
        ],
    );
    let (sender, receiver) = mpsc::channel();
    run_turn(
        &mut connection,
        "fixture-thread",
        &root,
        json!([]),
        TurnControl::reviewed(&AtomicBool::new(false), &receiver),
        UsageTracker::new(false, None, None),
        &mut |event| {
            if let TextEvent::Approval(Some(prompt)) = event {
                fs::remove_dir(&source).unwrap();
                sender
                    .send(ReviewDecision {
                        prompt: prompt.id,
                        accept: true,
                    })
                    .unwrap();
            }
            Ok(())
        },
    )
    .unwrap();
    drop(connection);
    assert_eq!(sent(&input)[1]["result"]["decision"], "decline");
}

#[test]
fn responds_once_to_the_exact_wire_id_and_with_the_explicit_choice() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for (wire, accept) in [(json!("7"), true), (json!(7), false)] {
        let unrelated = if wire.is_string() {
            json!(7)
        } else {
            json!("7")
        };
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                started(&root.join("review.md")),
                request(&wire, FILE_APPROVAL, Value::Null),
                json!({"method":"serverRequest/resolved","params":{"threadId":"fixture-thread","requestId":unrelated}}),
                completed("completed", Value::Null),
            ],
        );
        let (sender, receiver) = mpsc::channel();
        let mut closed = false;
        assert_eq!(
            run_turn(
                &mut connection,
                "fixture-thread",
                &root,
                json!([]),
                TurnControl::reviewed(&AtomicBool::new(false), &receiver),
                UsageTracker::new(false, None, None),
                &mut |event| {
                    match event {
                        TextEvent::Approval(Some(prompt)) => {
                            assert_eq!(
                                serde_json::to_value(&prompt).unwrap()["files"][0]["diff"],
                                "exact preview"
                            );
                            sender
                                .send(ReviewDecision {
                                    prompt: prompt.id + 1,
                                    accept: true,
                                })
                                .unwrap();
                            // Only the matching ID may be sent by the IPC resolver. Drain an
                            // intentionally stale test ID during the resolved notification below.
                            sender
                                .send(ReviewDecision {
                                    prompt: prompt.id,
                                    accept,
                                })
                                .unwrap();
                        }
                        TextEvent::Approval(None) => closed = true,
                        _ => (),
                    }
                    Ok(())
                }
            )
            .unwrap(),
            TextTurnOutcome::Completed
        );
        assert!(closed);
        let output = sent(&input);
        assert_eq!(output[0]["params"]["approvalPolicy"], "on-request");
        assert_eq!(
            output[0]["params"]["sandboxPolicy"],
            json!({"type":"readOnly","networkAccess":false})
        );
        let response = if accept { "accept" } else { "decline" };
        assert_eq!(
            output[1..],
            [json!({"id":wire,"result":{"decision":response}})]
        );
    }
}

#[test]
fn denies_paths_persistent_grants_and_shell_escalation_before_showing_a_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("project");
    fs::create_dir(&root).unwrap();
    let outside = temp.path().join("outside.txt");
    fs::write(&outside, "unchanged").unwrap();
    let hard_link = root.join("alias.txt");
    fs::hard_link(&outside, &hard_link).unwrap();
    for (path, method, grant) in [
        (outside, FILE_APPROVAL, Value::Null),
        (
            root.join("..").join("outside.txt"),
            FILE_APPROVAL,
            Value::Null,
        ),
        (root.join(".git").join("config"), FILE_APPROVAL, Value::Null),
        (hard_link, FILE_APPROVAL, Value::Null),
        (root.join("review.md"), FILE_APPROVAL, json!(root)),
        (
            root.join("review.md"),
            "item/commandExecution/requestApproval",
            Value::Null,
        ),
    ] {
        let mut input = Vec::new();
        let mut connection = frames(
            &mut input,
            &[
                turn_reply("inProgress"),
                started(&path),
                request(&json!(5), method, grant),
                completed("completed", Value::Null),
            ],
        );
        let (_, receiver) = mpsc::channel();
        run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            TurnControl::reviewed(&AtomicBool::new(false), &receiver),
            UsageTracker::new(false, None, None),
            &mut |event| {
                assert!(!matches!(event, TextEvent::Approval(_)));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            sent(&input)[1..],
            [json!({"id":5,"result":{"decision":"decline"}})]
        );
    }
}

#[test]
fn stop_cancels_the_active_prompt_and_wrong_thread_fails_closed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut input = Vec::new();
    let stop = AtomicBool::new(false);
    let (sender, receiver) = mpsc::channel();
    let wire = json!(17);
    let approval = request(&wire, FILE_APPROVAL, Value::Null);
    let mut connection = frames(
        &mut input,
        &[
            turn_reply("inProgress"),
            started(&root.join("review.md")),
            approval.clone(),
            json!({"id":2,"result":{}}),
            completed("interrupted", Value::Null),
        ],
    );
    assert_eq!(
        run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            TurnControl::reviewed(&stop, &receiver),
            UsageTracker::new(false, None, None),
            &mut |event| {
                if let TextEvent::Approval(Some(prompt)) = event {
                    sender
                        .send(ReviewDecision {
                            prompt: prompt.id,
                            accept: true,
                        })
                        .unwrap();
                    stop.store(true, Ordering::Relaxed);
                }
                Ok(())
            }
        )
        .unwrap(),
        TextTurnOutcome::Interrupted
    );
    let output = sent(&input);
    assert_eq!(output[1], json!({"id":wire,"result":{"decision":"cancel"}}));
    assert_eq!(output[2]["method"], "turn/interrupt");

    input.clear();
    let mut wrong = approval;
    wrong["params"]["threadId"] = json!("foreign-thread");
    stop.store(false, Ordering::Relaxed);
    let mut connection = frames(
        &mut input,
        &[
            turn_reply("inProgress"),
            started(&root.join("review.md")),
            wrong,
        ],
    );
    assert_eq!(
        run_turn(
            &mut connection,
            "fixture-thread",
            &root,
            json!([]),
            TurnControl::reviewed(&stop, &receiver),
            UsageTracker::new(false, None, None),
            &mut |event| {
                assert!(!matches!(event, TextEvent::Approval(_)));
                Ok(())
            }
        ),
        Err(ProbeError::Scope)
    );
    assert_eq!(sent(&input).len(), 1);
}
