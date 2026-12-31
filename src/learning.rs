//! Small original CPU learning core with deterministic initialization and Adam updates.
pub const MAX_LEARNING_PARAMETERS: usize = 100_000;
pub const MAX_TRAINING_BATCH: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LearningConfig {
    pub input_size: usize,
    pub output_size: usize,
    pub learning_rate: f64,
    pub beta1: f64,
    pub beta2: f64,
    pub epsilon: f64,
}
impl LearningConfig {
    pub fn new(
        input_size: usize,
        output_size: usize,
        learning_rate: f64,
    ) -> Result<Self, LearningError> {
        let config = Self {
            input_size,
            output_size,
            learning_rate,
            beta1: 0.9,
            beta2: 0.999,
            epsilon: 1e-8,
        };
        config.validate()?;
        Ok(config)
    }
    fn validate(self) -> Result<(), LearningError> {
        let count = self
            .input_size
            .checked_mul(self.output_size)
            .and_then(|n| n.checked_add(self.output_size))
            .ok_or(LearningError::ParameterLimit)?;
        if self.input_size == 0 || self.output_size == 0 || count > MAX_LEARNING_PARAMETERS {
            return Err(LearningError::ParameterLimit);
        }
        if !self.learning_rate.is_finite()
            || !(0.0..=1.0).contains(&self.learning_rate)
            || self.learning_rate == 0.0
        {
            return Err(LearningError::InvalidConfig);
        }
        if !self.beta1.is_finite()
            || !(0.0..1.0).contains(&self.beta1)
            || !self.beta2.is_finite()
            || !(0.0..1.0).contains(&self.beta2)
            || !self.epsilon.is_finite()
            || self.epsilon <= 0.0
        {
            return Err(LearningError::InvalidConfig);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct TrainingSample {
    pub input: Vec<f64>,
    pub target: Vec<f64>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrainingReport {
    pub examples: usize,
    pub loss_before: f64,
    pub loss_after: f64,
    pub step: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearningError {
    InvalidConfig,
    ParameterLimit,
    InvalidSample,
    EmptyBatch,
    BatchLimit,
    NonFinite,
    StepOverflow,
}
impl std::fmt::Display for LearningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for LearningError {}

#[derive(Debug, Clone)]
pub struct LearningCore {
    config: LearningConfig,
    weights: Vec<f64>,
    biases: Vec<f64>,
    first_moment: Vec<f64>,
    second_moment: Vec<f64>,
    step: u64,
}
impl LearningCore {
    pub fn new(seed: u64, config: LearningConfig) -> Result<Self, LearningError> {
        config.validate()?;
        let count = config.input_size * config.output_size + config.output_size;
        let scale = (6.0 / (config.input_size + config.output_size) as f64).sqrt();
        let mut weights = Vec::with_capacity(config.input_size * config.output_size);
        for index in 0..config.input_size * config.output_size {
            let value = splitmix64(seed ^ index as u64);
            let unit = (value >> 11) as f64 / ((1_u64 << 53) as f64);
            weights.push((unit * 2.0 - 1.0) * scale);
        }
        Ok(Self {
            config,
            weights,
            biases: vec![0.0; config.output_size],
            first_moment: vec![0.0; count],
            second_moment: vec![0.0; count],
            step: 0,
        })
    }
    pub fn config(&self) -> LearningConfig {
        self.config
    }
    pub fn step(&self) -> u64 {
        self.step
    }
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }
    pub fn biases(&self) -> &[f64] {
        &self.biases
    }
    pub fn predict(&self, input: &[f64]) -> Result<Vec<f64>, LearningError> {
        if input.len() != self.config.input_size || input.iter().any(|v| !v.is_finite()) {
            return Err(LearningError::InvalidSample);
        }
        let mut output = self.biases.clone();
        for (o, value) in output.iter_mut().enumerate() {
            for (i, x) in input.iter().enumerate() {
                *value += self.weights[o * self.config.input_size + i] * x;
            }
            if !value.is_finite() {
                return Err(LearningError::NonFinite);
            }
        }
        Ok(output)
    }
    /// One bounded mini-batch update for a linear dense layer, trained with MSE and Adam.
    /// Parameters and optimizer state are committed atomically after all values validate.
    pub fn train_batch(
        &mut self,
        batch: &[TrainingSample],
    ) -> Result<TrainingReport, LearningError> {
        if batch.is_empty() {
            return Err(LearningError::EmptyBatch);
        }
        if batch.len() > MAX_TRAINING_BATCH {
            return Err(LearningError::BatchLimit);
        }
        for sample in batch {
            if sample.input.len() != self.config.input_size
                || sample.target.len() != self.config.output_size
                || sample
                    .input
                    .iter()
                    .chain(&sample.target)
                    .any(|v| !v.is_finite())
            {
                return Err(LearningError::InvalidSample);
            }
        }
        let mut gradients = vec![0.0; self.weights.len() + self.biases.len()];
        let mut loss_before = 0.0;
        let normalizer = (batch.len() * self.config.output_size) as f64;
        for sample in batch {
            let prediction = self.predict(&sample.input)?;
            for output in 0..self.config.output_size {
                let error = prediction[output] - sample.target[output];
                loss_before += error * error / (2.0 * normalizer);
                gradients[self.weights.len() + output] += error / normalizer;
                for input in 0..self.config.input_size {
                    gradients[output * self.config.input_size + input] +=
                        error * sample.input[input] / normalizer;
                }
            }
        }
        if !loss_before.is_finite() || gradients.iter().any(|v| !v.is_finite()) {
            return Err(LearningError::NonFinite);
        }
        let next_step = self
            .step
            .checked_add(1)
            .ok_or(LearningError::StepOverflow)?;
        let mut weights = self.weights.clone();
        let mut biases = self.biases.clone();
        let mut first = self.first_moment.clone();
        let mut second = self.second_moment.clone();
        let correction1 = 1.0 - self.config.beta1.powf(next_step as f64);
        let correction2 = 1.0 - self.config.beta2.powf(next_step as f64);
        let mut parameters = weights.iter_mut().chain(biases.iter_mut());
        for (index, parameter) in parameters.by_ref().enumerate() {
            let gradient = gradients[index];
            first[index] = self.config.beta1 * first[index] + (1.0 - self.config.beta1) * gradient;
            second[index] =
                self.config.beta2 * second[index] + (1.0 - self.config.beta2) * gradient * gradient;
            let m_hat = first[index] / correction1;
            let v_hat = second[index] / correction2;
            *parameter -= self.config.learning_rate * m_hat / (v_hat.sqrt() + self.config.epsilon);
        }
        if weights
            .iter()
            .chain(&biases)
            .chain(&first)
            .chain(&second)
            .any(|v| !v.is_finite())
        {
            return Err(LearningError::NonFinite);
        }
        let mut staged = self.clone();
        staged.weights = weights;
        staged.biases = biases;
        staged.first_moment = first;
        staged.second_moment = second;
        staged.step = next_step;
        let mut loss_after = 0.0;
        for sample in batch {
            let prediction = staged.predict(&sample.input)?;
            for (actual, target) in prediction.iter().zip(&sample.target) {
                let error = actual - target;
                loss_after += error * error / (2.0 * normalizer);
            }
        }
        if !loss_after.is_finite() {
            return Err(LearningError::NonFinite);
        }
        *self = staged;
        Ok(TrainingReport {
            examples: batch.len(),
            loss_before,
            loss_after,
            step: next_step,
        })
    }
}
fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}
