//! 読み方の印。

/// NUMPRS_LEADING_WHITE。
pub const LEADING_WHITE: u32 = 1;

/// NUMPRS_TRAILING_WHITE。
pub const TRAILING_WHITE: u32 = 2;

/// NUMPRS_LEADING_PLUS。
pub const LEADING_PLUS: u32 = 4;

/// NUMPRS_TRAILING_PLUS。
pub const TRAILING_PLUS: u32 = 8;

/// NUMPRS_LEADING_MINUS。
pub const LEADING_MINUS: u32 = 0x10;

/// NUMPRS_TRAILING_MINUS。
pub const TRAILING_MINUS: u32 = 0x20;

/// NUMPRS_HEX_OCT。
pub const HEX_OCT: u32 = 0x40;

/// NUMPRS_PARENS。
pub const PARENS: u32 = 0x80;

/// NUMPRS_DECIMAL。
pub const DECIMAL: u32 = 0x100;

/// NUMPRS_THOUSANDS。
pub const THOUSANDS: u32 = 0x200;

/// NUMPRS_CURRENCY。
pub const CURRENCY: u32 = 0x400;

/// NUMPRS_EXPONENT。
pub const EXPONENT: u32 = 0x800;

/// NUMPRS_USE_ALL (入る旗だけ)。
pub const USE_ALL: u32 = 0x1000;

/// NUMPRS_NEG (出る旗だけ)。
pub const NEG: u32 = 0x1_0000;

/// NUMPRS_INEXACT (出る旗だけ)。
pub const INEXACT: u32 = 0x2_0000;
