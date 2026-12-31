use dyno_box::reasoning::*;
fn rule(
    id: &str,
    premise: &str,
    op: Comparison,
    value: f64,
    key: &str,
    result: f64,
) -> InferenceRule {
    InferenceRule {
        id: id.into(),
        premises: vec![Premise {
            key: premise.into(),
            comparison: op,
            value,
        }],
        conclusion: Conclusion {
            key: key.into(),
            value: result,
        },
    }
}
#[test]
fn arithmetic_precedence_and_parentheses() {
    assert_eq!(evaluate_expression("2 + 3 * (4 - 1) / 3").unwrap(), 5.0);
    assert_eq!(evaluate_expression("-2 * (3 + 4)").unwrap(), -14.0);
}
#[test]
fn arithmetic_rejects_bad_input_and_division_by_zero() {
    assert_eq!(
        evaluate_expression("2 / (3-3)"),
        Err(ReasoningError::DivisionByZero)
    );
    assert_eq!(
        evaluate_expression("1 + unknown"),
        Err(ReasoningError::InvalidExpression)
    );
    assert_eq!(
        evaluate_expression("1 2"),
        Err(ReasoningError::InvalidExpression)
    );
}
#[test]
fn forward_chaining_derives_multi_step_facts_deterministically() {
    let mut r = Reasoner::new();
    r.set_fact("temperature", 40.0).unwrap();
    r.add_rule(rule(
        "hot",
        "temperature",
        Comparison::Greater,
        30.0,
        "hot",
        1.0,
    ))
    .unwrap();
    r.add_rule(rule("alert", "hot", Comparison::Equal, 1.0, "alert", 1.0))
        .unwrap();
    let report = r.infer().unwrap();
    assert_eq!(report.derived_facts, 2);
    assert_eq!(r.facts().get("alert"), Some(&1.0));
    assert_eq!(report.trace.len(), 2);
}
#[test]
fn conflicting_conclusions_fail_without_partial_commit() {
    let mut r = Reasoner::new();
    r.set_fact("ready", 1.0).unwrap();
    r.add_rule(rule("one", "ready", Comparison::Equal, 1.0, "answer", 7.0))
        .unwrap();
    r.add_rule(rule("two", "ready", Comparison::Equal, 1.0, "answer", 8.0))
        .unwrap();
    assert_eq!(r.infer(), Err(ReasoningError::ConflictingConclusion));
    assert_eq!(r.facts().get("answer"), None);
}
#[test]
fn invalid_values_and_keys_are_rejected() {
    let mut r = Reasoner::new();
    assert_eq!(r.set_fact("bad key", 1.0), Err(ReasoningError::InvalidKey));
    assert_eq!(
        r.set_fact("nan", f64::NAN),
        Err(ReasoningError::NonFiniteValue)
    );
}
#[test]
fn repeated_inference_is_idempotent() {
    let mut r = Reasoner::new();
    r.set_fact("x", 2.0).unwrap();
    r.add_rule(rule("copy", "x", Comparison::Greater, 1.0, "y", 3.0))
        .unwrap();
    assert_eq!(r.infer().unwrap().derived_facts, 1);
    assert_eq!(r.infer().unwrap().derived_facts, 0);
}
