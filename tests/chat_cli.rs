use std::process::Command;

fn run_chat(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_dyno-box"))
        .arg("chat")
        .args(args)
        .output()
        .expect("chat CLI should start")
}

#[test]
fn chat_cli_uses_native_language_engine() {
    let output = run_chat(&["नमस्ते"]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "नमस्ते! मैं आपकी क्या मदद कर सकता हूँ?"
    );
}

#[test]
fn chat_cli_retrieves_facts_supplied_by_the_session_bridge() {
    let output = run_chat(&[
        "what is dyno",
        "--fact",
        "What is DYNO?",
        "A numerical computing project.",
    ]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "A numerical computing project."
    );
}

#[test]
fn chat_cli_rejects_malformed_fact_arguments() {
    let output = run_chat(&["hello", "--fact", "question"]);
    assert!(!output.status.success());
}
