//! Stable EAN-13 encoding and the print tile's resolution-independent layout.
//!
//! This module has no I/O and no font or image dependency. The resource-access
//! renderer turns this plan into pixels; tests can inspect the module pattern
//! and geometry without rendering anything.

use crate::utilities::isbn::Isbn;

/// One EAN-13 symbol without quiet zones.
pub const EAN13_MODULES: usize = 95;
pub const QUIET_ZONE_LEFT: usize = 11;
pub const QUIET_ZONE_RIGHT: usize = 7;
pub const FULL_MODULES: usize = QUIET_ZONE_LEFT + EAN13_MODULES + QUIET_ZONE_RIGHT;

/// Approved lab geometry: 60% of the nominal 70-module bar height.
pub const BAR_HEIGHT_MODULES: u32 = 42;
pub const GUARD_DESCENT_MODULES: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarcodeGeometry {
    pub width_px: u32,
    pub height_px: u32,
    pub module_px: u32,
    pub left_pad_px: u32,
    pub bar_top_px: u32,
    pub bar_height_px: u32,
    pub guard_height_px: u32,
    pub caption_baseline_px: f32,
    pub caption_size_px: f32,
    pub digits_baseline_px: f32,
    pub digits_size_px: f32,
    pub first_digit_right_x_px: f32,
    pub left_group_center_x_px: f32,
    pub right_group_center_x_px: f32,
}

/// 920 x 480 px at 576 dpi is 40.57 x 21.17 mm, the starter's 115 x 60 pt slot.
pub const GEOMETRY: BarcodeGeometry = BarcodeGeometry {
    width_px: 920,
    height_px: 480,
    module_px: 8,
    left_pad_px: 8,
    bar_top_px: 72,
    bar_height_px: BAR_HEIGHT_MODULES * 8,
    guard_height_px: (BAR_HEIGHT_MODULES + GUARD_DESCENT_MODULES) * 8,
    caption_baseline_px: 51.0,
    caption_size_px: 56.0,
    digits_baseline_px: 474.0,
    digits_size_px: 80.0,
    first_digit_right_x_px: 57.0,
    left_group_center_x_px: 288.0,
    right_group_center_x_px: 664.0,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ean13Tile {
    /// 113 modules including the 11-left / 7-right quiet zones.
    pub modules: Vec<bool>,
    /// Modules inside a start, middle, or end guard. These bars extend downward.
    pub guard_modules: Vec<bool>,
    pub first_digit: char,
    pub left_digits: String,
    pub right_digits: String,
    pub caption: String,
}

impl Ean13Tile {
    pub fn from_isbn(isbn: &Isbn) -> Self {
        debug_assert_eq!(isbn.digits().len(), 13);
        let (first_digit, left_digits, right_digits) = isbn.human_readable_groups();
        let core = ean13_modules(isbn.digits());
        let mut modules = vec![false; QUIET_ZONE_LEFT];
        modules.extend(core);
        modules.extend(std::iter::repeat_n(false, QUIET_ZONE_RIGHT));

        let mut guard_modules = vec![false; FULL_MODULES];
        for index in (QUIET_ZONE_LEFT..QUIET_ZONE_LEFT + 3)
            .chain(56..61)
            .chain(103..106)
        {
            guard_modules[index] = true;
        }

        Self {
            modules,
            guard_modules,
            first_digit,
            left_digits: left_digits.to_string(),
            right_digits: right_digits.to_string(),
            caption: isbn.caption(),
        }
    }
}

/// The 95-bit EAN-13 symbol, left to right, without quiet zones.
pub fn ean13_modules(digits: &str) -> Vec<bool> {
    debug_assert_eq!(digits.len(), 13);
    let parity = parity_pattern(digits.as_bytes()[0]);
    let mut modules = Vec::with_capacity(EAN13_MODULES);
    push_pattern(&mut modules, "101");
    for (index, digit) in digits[1..7].bytes().enumerate() {
        let pattern = if parity[index] == b'L' {
            left_code(digit)
        } else {
            left_odd_code(digit)
        };
        push_pattern(&mut modules, pattern);
    }
    push_pattern(&mut modules, "01010");
    for digit in digits[7..13].bytes() {
        push_pattern(&mut modules, right_code(digit));
    }
    push_pattern(&mut modules, "101");
    debug_assert_eq!(modules.len(), EAN13_MODULES);
    modules
}

fn push_pattern(modules: &mut Vec<bool>, pattern: &str) {
    modules.extend(pattern.bytes().map(|bit| bit == b'1'));
}

/// The first digit selects L/G parity for the six left-hand digits.
fn parity_pattern(first_digit: u8) -> &'static [u8; 6] {
    match first_digit {
        b'0' => b"LLLLLL",
        b'1' => b"LLGLGG",
        b'2' => b"LLGGLG",
        b'3' => b"LLGGGL",
        b'4' => b"LGLLGG",
        b'5' => b"LGGLLG",
        b'6' => b"LGGGLL",
        b'7' => b"LGLGLG",
        b'8' => b"LGLGGL",
        b'9' => b"LGGLGL",
        _ => b"LLLLLL",
    }
}

fn left_code(digit: u8) -> &'static str {
    match digit {
        b'0' => "0001101",
        b'1' => "0011001",
        b'2' => "0010011",
        b'3' => "0111101",
        b'4' => "0100011",
        b'5' => "0110001",
        b'6' => "0101111",
        b'7' => "0111011",
        b'8' => "0110111",
        b'9' => "0001011",
        _ => "0001101",
    }
}

fn left_odd_code(digit: u8) -> &'static str {
    match digit {
        b'0' => "0100111",
        b'1' => "0110011",
        b'2' => "0011011",
        b'3' => "0100001",
        b'4' => "0011101",
        b'5' => "0111001",
        b'6' => "0000101",
        b'7' => "0010001",
        b'8' => "0001001",
        b'9' => "0010111",
        _ => "0100111",
    }
}

fn right_code(digit: u8) -> &'static str {
    match digit {
        b'0' => "1110010",
        b'1' => "1100110",
        b'2' => "1101100",
        b'3' => "1000010",
        b'4' => "1011100",
        b'5' => "1001110",
        b'6' => "1010000",
        b'7' => "1000100",
        b'8' => "1001000",
        b'9' => "1110100",
        _ => "1110010",
    }
}

#[cfg(test)]
#[path = "barcode_tests.rs"]
mod tests;
