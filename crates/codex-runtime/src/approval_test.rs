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

const FILE_APPROVAL: &str = "item/fileChange/requestApproval";

fn sent(input: &[u8]) -> Vec<Value> {
    std::str::from_utf8(input)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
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
