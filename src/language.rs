//! Small offline bilingual command/fact response layer.
//! It intentionally makes no claim of open-domain language understanding.
use crate::reasoning::evaluate_expression;
use std::collections::BTreeMap;

pub const MAX_LANGUAGE_INPUT_BYTES: usize = 4_096;
pub const MAX_LANGUAGE_FACTS: usize = 10_000;
pub const MAX_LANGUAGE_KEY_BYTES: usize = 256;
pub const MAX_LANGUAGE_ANSWER_BYTES: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Hindi,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseKind {
    Greeting,
    Thanks,
    Arithmetic,
    StoredFact,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageResponse {
    pub language: Language,
    pub kind: ResponseKind,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageError {
    EmptyInput,
    InputTooLong,
    InvalidFact,
    FactCapacity,
}
impl std::fmt::Display for LanguageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for LanguageError {}

#[derive(Debug, Clone, Default)]
pub struct LanguageEngine {
    facts: BTreeMap<String, String>,
}
impl LanguageEngine {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn fact_count(&self) -> usize {
        self.facts.len()
    }
    pub fn remember(
        &mut self,
        question: &str,
        answer: &str,
    ) -> Result<Option<String>, LanguageError> {
        if question.trim().is_empty()
            || question.len() > MAX_LANGUAGE_KEY_BYTES
            || answer.trim().is_empty()
            || answer.len() > MAX_LANGUAGE_ANSWER_BYTES
            || question.chars().any(char::is_control)
        {
            return Err(LanguageError::InvalidFact);
        }
        let key = normalize(question);
        if key.is_empty() {
            return Err(LanguageError::InvalidFact);
        }
        if !self.facts.contains_key(&key) && self.facts.len() >= MAX_LANGUAGE_FACTS {
            return Err(LanguageError::FactCapacity);
        }
        Ok(self.facts.insert(key, answer.to_owned()))
    }
    pub fn respond(&self, input: &str) -> Result<LanguageResponse, LanguageError> {
        if input.trim().is_empty() {
            return Err(LanguageError::EmptyInput);
        }
        if input.len() > MAX_LANGUAGE_INPUT_BYTES {
            return Err(LanguageError::InputTooLong);
        }
        let language = detect_language(input);
        let normalized = normalize(input);
        if is_greeting(&normalized) {
            return Ok(reply(
                language,
                ResponseKind::Greeting,
                "Hello! How can I help?",
                "नमस्ते! मैं आपकी क्या मदद कर सकता हूँ?",
            ));
        }
        if is_thanks(&normalized) {
            return Ok(reply(
                language,
                ResponseKind::Thanks,
                "You're welcome.",
                "आपका स्वागत है।",
            ));
        }
        if let Some(answer) = self.facts.get(&normalized) {
            return Ok(LanguageResponse {
                language,
                kind: ResponseKind::StoredFact,
                text: answer.clone(),
            });
        }
        if let Some(expression) = arithmetic_expression(input) {
            if let Ok(value) = evaluate_expression(expression) {
                let text = if language == Language::Hindi {
                    format!("परिणाम: {value}")
                } else {
                    format!("Result: {value}")
                };
                return Ok(LanguageResponse {
                    language,
                    kind: ResponseKind::Arithmetic,
                    text,
                });
            }
        }
        let text = if language == Language::Hindi {
            "इस offline prototype में अभी केवल संग्रहित तथ्यों और सीमित गणनाओं का उत्तर उपलब्ध है।".to_owned()
        } else {
            "This offline prototype currently answers stored facts and bounded arithmetic only."
                .to_owned()
        };
        Ok(LanguageResponse {
            language,
            kind: ResponseKind::Unknown,
            text,
        })
    }
}
fn reply(language: Language, kind: ResponseKind, english: &str, hindi: &str) -> LanguageResponse {
    LanguageResponse {
        language,
        kind,
        text: if language == Language::Hindi {
            hindi
        } else {
            english
        }
        .to_owned(),
    }
}
fn detect_language(input: &str) -> Language {
    if input
        .chars()
        .any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
    {
        Language::Hindi
    } else {
        Language::English
    }
}
fn normalize(input: &str) -> String {
    input
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_ascii_punctuation() && !c.is_whitespace() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn is_greeting(input: &str) -> bool {
    matches!(input, "hi" | "hello" | "hey" | "नमस्ते" | "नमस्कार" | "प्रणाम")
}
fn is_thanks(input: &str) -> bool {
    matches!(input, "thanks" | "thank you" | "धन्यवाद" | "शुक्रिया")
}
fn arithmetic_expression(input: &str) -> Option<&str> {
    let trimmed = input.trim();
    for prefix in [
        "calculate ",
        "solve ",
        "what is ",
        "गणना करो ",
        "गणना ",
        "हल करो ",
        "कितना होगा ",
    ] {
        if trimmed.to_lowercase().starts_with(prefix) {
            return Some(trimmed[prefix.len()..].trim().trim_end_matches('?'));
        }
    }
    None
}
