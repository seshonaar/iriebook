//! ISBN identity and normalisation.
//!
//! The barcode always encodes ISBN-13. This module owns the stable rules:
//! accepting ISBN-10 or ISBN-13, validating the check digit, converting to the
//! 978 Bookland prefix, and choosing the display form. It performs no I/O and
//! knows nothing about barcodes, fonts, or print geometry.

use thiserror::Error;

const BOOKLAND_PREFIX: &str = "978";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Isbn {
    digits: String,
    display: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IsbnError {
    #[error("ISBN must contain 10 or 13 digits: {0:?}")]
    Length(String),
    #[error("ISBN contains an invalid character: {0:?}")]
    InvalidCharacter(char),
    #[error("ISBN check digit is invalid: {0:?}")]
    CheckDigit(String),
    #[error("ISBN-10 may use X only as its final check digit: {0:?}")]
    InvalidX(String),
}

impl Isbn {
    /// Parse an ISBN-10 or ISBN-13, validate it, and normalise to 13 digits.
    ///
    /// Hyphenated ISBN-13 input keeps its hyphens for display. ISBN-10 input
    /// with hyphens gets the 978 prefix and the new check digit while keeping
    /// the publisher grouping; unhyphenated input displays as 13 plain digits.
    pub fn parse(raw: &str) -> Result<Self, IsbnError> {
        let body = strip_isbn_label(raw);
        let mut digits = String::new();
        let mut has_hyphen = false;
        for ch in body.chars() {
            match ch {
                '0'..='9' => digits.push(ch),
                'X' | 'x' => digits.push('X'),
                '-' => has_hyphen = true,
                other if other.is_whitespace() => {}
                other => return Err(IsbnError::InvalidCharacter(other)),
            }
        }

        if digits.contains('X') && (digits.len() != 10 || !digits.ends_with('X')) {
            return Err(IsbnError::InvalidX(raw.trim().to_string()));
        }

        match digits.len() {
            13 => {
                let check = isbn13_check_digit(&digits[..12]);
                if digits.as_bytes()[12] != b'0' + check {
                    return Err(IsbnError::CheckDigit(raw.trim().to_string()));
                }
                let display = if has_hyphen {
                    compact_whitespace(body)
                } else {
                    digits.clone()
                };
                Ok(Self { digits, display })
            }
            10 => {
                if !isbn10_check_digit_is_valid(&digits) {
                    return Err(IsbnError::CheckDigit(raw.trim().to_string()));
                }
                let body13 = format!("{BOOKLAND_PREFIX}{}", &digits[..9]);
                let check = isbn13_check_digit(&body13);
                let digits13 = format!("{body13}{check}");
                let display = if has_hyphen {
                    let compact = compact_whitespace(body);
                    let without_check = &compact[..compact.len() - 1];
                    format!("{BOOKLAND_PREFIX}-{without_check}{check}")
                } else {
                    digits13.clone()
                };
                Ok(Self {
                    digits: digits13,
                    display,
                })
            }
            _ => Err(IsbnError::Length(raw.trim().to_string())),
        }
    }

    /// The 13 digits that the barcode encodes.
    pub fn digits(&self) -> &str {
        &self.digits
    }

    /// Reader-facing form, usually hyphenated when the source was hyphenated.
    pub fn display(&self) -> &str {
        &self.display
    }

    /// The caption above the bars.
    pub fn caption(&self) -> String {
        format!("ISBN {}", self.display)
    }

    /// The first digit and the two six-digit groups for EAN-13 human-readable text.
    pub fn human_readable_groups(&self) -> (char, &str, &str) {
        let first = self.digits.chars().next().unwrap_or('0');
        (first, &self.digits[1..7], &self.digits[7..13])
    }
}

fn strip_isbn_label(raw: &str) -> &str {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    for label in ["isbn-13", "isbn-10", "isbn"] {
        if lower.starts_with(label) {
            let rest = &trimmed[label.len()..];
            return rest.trim_start_matches(|ch: char| ch == ':' || ch.is_whitespace());
        }
    }
    trimmed
}

fn compact_whitespace(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

fn isbn10_check_digit_is_valid(digits: &str) -> bool {
    digits
        .chars()
        .enumerate()
        .map(|(index, ch)| {
            let value = if ch == 'X' {
                10
            } else {
                ch.to_digit(10).unwrap_or(0)
            };
            (10 - index as u32) * value
        })
        .sum::<u32>()
        % 11
        == 0
}

fn isbn13_check_digit(first_twelve: &str) -> u8 {
    let sum: u32 = first_twelve
        .chars()
        .enumerate()
        .map(|(index, ch)| {
            let value = ch.to_digit(10).unwrap_or(0);
            if index % 2 == 0 { value } else { value * 3 }
        })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

#[cfg(test)]
#[path = "isbn_tests.rs"]
mod tests;
