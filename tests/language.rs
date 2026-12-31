use dyno_box::{Language, LanguageEngine, LanguageError, ResponseKind};
#[test]
fn bilingual_greetings_and_thanks() {
    let engine = LanguageEngine::new();
    let en = engine.respond("Hello!").unwrap();
    let hi = engine.respond("नमस्ते").unwrap();
    assert_eq!(en.kind, ResponseKind::Greeting);
    assert_eq!(en.language, Language::English);
    assert_eq!(hi.kind, ResponseKind::Greeting);
    assert_eq!(hi.language, Language::Hindi);
    assert_eq!(engine.respond("धन्यवाद").unwrap().kind, ResponseKind::Thanks);
}
#[test]
fn arithmetic_queries_are_evaluated_offline() {
    let engine = LanguageEngine::new();
    assert_eq!(
        engine.respond("calculate 12 * (3 + 2)").unwrap().text,
        "Result: 60"
    );
    assert_eq!(
        engine.respond("गणना करो 10 + 5").unwrap().text,
        "परिणाम: 15"
    );
}
#[test]
fn stored_facts_are_retrieved_exactly() {
    let mut engine = LanguageEngine::new();
    engine
        .remember("What is DYNO?", "A numerical computing project.")
        .unwrap();
    assert_eq!(
        engine.respond("what is dyno").unwrap().text,
        "A numerical computing project."
    );
}
#[test]
fn unknown_requests_are_honest_and_bounded() {
    let engine = LanguageEngine::new();
    assert_eq!(
        engine.respond("Explain quantum gravity").unwrap().kind,
        ResponseKind::Unknown
    );
    assert_eq!(engine.respond(""), Err(LanguageError::EmptyInput));
    assert_eq!(
        engine.respond(&"x".repeat(4097)),
        Err(LanguageError::InputTooLong)
    );
}
