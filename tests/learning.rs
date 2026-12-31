use dyno_box::{LearningConfig, LearningCore, LearningError, TrainingSample};
#[test]
fn deterministic_initialization_and_prediction() {
    let config = LearningConfig::new(2, 1, 0.02).unwrap();
    let a = LearningCore::new(9, config).unwrap();
    let b = LearningCore::new(9, config).unwrap();
    assert_eq!(a.weights(), b.weights());
    assert_eq!(
        a.predict(&[0.2, 0.7]).unwrap(),
        b.predict(&[0.2, 0.7]).unwrap()
    );
}
#[test]
fn adam_training_reduces_linear_regression_loss() {
    let config = LearningConfig::new(1, 1, 0.03).unwrap();
    let mut model = LearningCore::new(42, config).unwrap();
    let batch: Vec<_> = (-20..=20)
        .map(|x| {
            let input = x as f64 / 10.0;
            TrainingSample {
                input: vec![input],
                target: vec![2.0 * input + 1.0],
            }
        })
        .collect();
    let first = model.train_batch(&batch).unwrap();
    let mut last = first;
    for _ in 0..250 {
        last = model.train_batch(&batch).unwrap();
    }
    assert!(
        last.loss_after < first.loss_before * 0.02,
        "initial={} final={}",
        first.loss_before,
        last.loss_after
    );
    assert_eq!(model.step(), 251);
}
#[test]
fn invalid_batch_is_rejected_without_parameter_mutation() {
    let mut model = LearningCore::new(1, LearningConfig::new(2, 1, 0.01).unwrap()).unwrap();
    let before = model.weights().to_vec();
    let bad = [TrainingSample {
        input: vec![1.0],
        target: vec![2.0],
    }];
    assert_eq!(model.train_batch(&bad), Err(LearningError::InvalidSample));
    assert_eq!(model.weights(), before);
    assert_eq!(model.step(), 0);
}
#[test]
fn empty_batches_and_invalid_configs_are_rejected() {
    assert_eq!(model_empty_batch(), Err(LearningError::EmptyBatch));
    assert!(LearningConfig::new(0, 1, 0.01).is_err());
    assert!(LearningConfig::new(1, 1, f64::NAN).is_err());
}
fn model_empty_batch() -> Result<dyno_box::TrainingReport, LearningError> {
    let mut model = LearningCore::new(1, LearningConfig::new(1, 1, 0.01)?).unwrap();
    model.train_batch(&[])
}
