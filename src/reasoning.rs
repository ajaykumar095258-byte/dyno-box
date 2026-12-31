//! Bounded deterministic numerical and symbolic forward-chaining reasoner.
use std::collections::BTreeMap;

pub const MAX_REASONING_FACTS: usize = 10_000;
pub const MAX_REASONING_RULES: usize = 10_000;
pub const MAX_REASONING_ROUNDS: usize = 256;
pub const MAX_REASONING_PREMISES: usize = 32;
pub const MAX_REASONING_KEY_BYTES: usize = 64;
pub const MAX_EXPRESSION_BYTES: usize = 512;
const MAX_EXPRESSION_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Premise {
    pub key: String,
    pub comparison: Comparison,
    pub value: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Conclusion {
    pub key: String,
    pub value: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct InferenceRule {
    pub id: String,
    pub premises: Vec<Premise>,
    pub conclusion: Conclusion,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InferenceStep {
    pub round: usize,
    pub rule_index: usize,
    pub value: f64,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReasoningReport {
    pub rounds: usize,
    pub derived_facts: usize,
    pub trace: Vec<InferenceStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasoningError {
    InvalidKey,
    NonFiniteValue,
    InvalidRule,
    FactCapacity,
    RuleCapacity,
    ConflictingConclusion,
    IterationLimit,
    InvalidExpression,
    DivisionByZero,
    ExpressionTooLong,
    ExpressionTooDeep,
}
impl std::fmt::Display for ReasoningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ReasoningError {}

#[derive(Debug, Clone)]
pub struct Reasoner {
    facts: BTreeMap<String, f64>,
    rules: Vec<InferenceRule>,
}
impl Default for Reasoner {
    fn default() -> Self {
        Self::new()
    }
}
impl Reasoner {
    pub fn new() -> Self {
        Self {
            facts: BTreeMap::new(),
            rules: Vec::new(),
        }
    }
    pub fn facts(&self) -> &BTreeMap<String, f64> {
        &self.facts
    }
    pub fn rules(&self) -> &[InferenceRule] {
        &self.rules
    }
    pub fn set_fact(&mut self, key: &str, value: f64) -> Result<Option<f64>, ReasoningError> {
        validate_key(key)?;
        validate_value(value)?;
        if !self.facts.contains_key(key) && self.facts.len() >= MAX_REASONING_FACTS {
            return Err(ReasoningError::FactCapacity);
        }
        Ok(self.facts.insert(key.to_owned(), value))
    }
    pub fn add_rule(&mut self, rule: InferenceRule) -> Result<usize, ReasoningError> {
        validate_key(&rule.id)?;
        validate_key(&rule.conclusion.key)?;
        validate_value(rule.conclusion.value)?;
        if rule.premises.is_empty() || rule.premises.len() > MAX_REASONING_PREMISES {
            return Err(ReasoningError::InvalidRule);
        }
        for p in &rule.premises {
            validate_key(&p.key)?;
            validate_value(p.value)?;
        }
        if self.rules.len() >= MAX_REASONING_RULES {
            return Err(ReasoningError::RuleCapacity);
        }
        self.rules.push(rule);
        Ok(self.rules.len() - 1)
    }
    /// Deterministic forward chaining. All changes are staged and committed only on success.
    pub fn infer(&mut self) -> Result<ReasoningReport, ReasoningError> {
        let mut staged = self.facts.clone();
        let mut report = ReasoningReport::default();
        for round in 1..=MAX_REASONING_ROUNDS {
            let mut changed = false;
            for (index, rule) in self.rules.iter().enumerate() {
                if rule.premises.iter().all(|p| {
                    staged
                        .get(&p.key)
                        .is_some_and(|v| compare(*v, p.comparison, p.value))
                }) {
                    match staged.get(&rule.conclusion.key).copied() {
                        Some(existing) if existing.to_bits() != rule.conclusion.value.to_bits() => {
                            return Err(ReasoningError::ConflictingConclusion)
                        }
                        Some(_) => {}
                        None => {
                            if staged.len() >= MAX_REASONING_FACTS {
                                return Err(ReasoningError::FactCapacity);
                            }
                            staged.insert(rule.conclusion.key.clone(), rule.conclusion.value);
                            report.trace.push(InferenceStep {
                                round,
                                rule_index: index,
                                value: rule.conclusion.value,
                            });
                            report.derived_facts += 1;
                            changed = true;
                        }
                    }
                }
            }
            report.rounds = round;
            if !changed {
                self.facts = staged;
                return Ok(report);
            }
        }
        Err(ReasoningError::IterationLimit)
    }
}
fn validate_key(key: &str) -> Result<(), ReasoningError> {
    if key.is_empty()
        || key.len() > MAX_REASONING_KEY_BYTES
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
    {
        return Err(ReasoningError::InvalidKey);
    }
    Ok(())
}
fn validate_value(value: f64) -> Result<(), ReasoningError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(ReasoningError::NonFiniteValue)
    }
}
fn compare(a: f64, op: Comparison, b: f64) -> bool {
    match op {
        Comparison::Equal => a == b,
        Comparison::NotEqual => a != b,
        Comparison::Greater => a > b,
        Comparison::GreaterOrEqual => a >= b,
        Comparison::Less => a < b,
        Comparison::LessOrEqual => a <= b,
    }
}

/// Evaluates a bounded arithmetic expression with precedence and parentheses.
pub fn evaluate_expression(input: &str) -> Result<f64, ReasoningError> {
    if input.len() > MAX_EXPRESSION_BYTES {
        return Err(ReasoningError::ExpressionTooLong);
    }
    let mut parser = Parser {
        bytes: input.as_bytes(),
        cursor: 0,
        depth: 0,
    };
    let value = parser.expression()?;
    parser.whitespace();
    if parser.cursor != parser.bytes.len() {
        return Err(ReasoningError::InvalidExpression);
    }
    validate_value(value)?;
    Ok(value)
}
struct Parser<'a> {
    bytes: &'a [u8],
    cursor: usize,
    depth: usize,
}
impl Parser<'_> {
    fn whitespace(&mut self) {
        while self
            .bytes
            .get(self.cursor)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.cursor += 1;
        }
    }
    fn expression(&mut self) -> Result<f64, ReasoningError> {
        let mut value = self.term()?;
        loop {
            self.whitespace();
            match self.bytes.get(self.cursor).copied() {
                Some(b'+') => {
                    self.cursor += 1;
                    value += self.term()?;
                }
                Some(b'-') => {
                    self.cursor += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
        }
        validate_value(value)?;
        Ok(value)
    }
    fn term(&mut self) -> Result<f64, ReasoningError> {
        let mut value = self.factor()?;
        loop {
            self.whitespace();
            match self.bytes.get(self.cursor).copied() {
                Some(b'*') => {
                    self.cursor += 1;
                    value *= self.factor()?;
                }
                Some(b'/') => {
                    self.cursor += 1;
                    let rhs = self.factor()?;
                    if rhs == 0.0 {
                        return Err(ReasoningError::DivisionByZero);
                    }
                    value /= rhs;
                }
                _ => break,
            }
        }
        validate_value(value)?;
        Ok(value)
    }
    fn factor(&mut self) -> Result<f64, ReasoningError> {
        self.whitespace();
        match self.bytes.get(self.cursor).copied() {
            Some(b'+') => {
                self.cursor += 1;
                self.factor()
            }
            Some(b'-') => {
                self.cursor += 1;
                Ok(-self.factor()?)
            }
            Some(b'(') => {
                self.depth += 1;
                if self.depth > MAX_EXPRESSION_DEPTH {
                    return Err(ReasoningError::ExpressionTooDeep);
                }
                self.cursor += 1;
                let value = self.expression()?;
                self.whitespace();
                if self.bytes.get(self.cursor) != Some(&b')') {
                    return Err(ReasoningError::InvalidExpression);
                }
                self.cursor += 1;
                self.depth -= 1;
                Ok(value)
            }
            Some(b'0'..=b'9') | Some(b'.') => self.number(),
            _ => Err(ReasoningError::InvalidExpression),
        }
    }
    fn number(&mut self) -> Result<f64, ReasoningError> {
        let start = self.cursor;
        let mut dot = false;
        let mut digits = 0;
        while let Some(byte) = self.bytes.get(self.cursor).copied() {
            if byte.is_ascii_digit() {
                digits += 1;
                self.cursor += 1;
            } else if byte == b'.' && !dot {
                dot = true;
                self.cursor += 1;
            } else {
                break;
            }
        }
        if digits == 0 {
            return Err(ReasoningError::InvalidExpression);
        }
        let text = std::str::from_utf8(&self.bytes[start..self.cursor])
            .map_err(|_| ReasoningError::InvalidExpression)?;
        let value: f64 = text
            .parse()
            .map_err(|_| ReasoningError::InvalidExpression)?;
        validate_value(value)?;
        Ok(value)
    }
}
