//! `%` の後ろの指定 (旗・幅・精度・長さ) の読み取り。

use super::{Arguments, LIMIT, Unformatted};

/// 指定の旗。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Flags {
    pub(super) left: bool,
    pub(super) plus: bool,
    pub(super) space: bool,
    pub(super) alternate: bool,
    pub(super) zero: bool,
}

/// 長さの指定の、読む幅 (ビット)。
#[derive(Clone, Copy, Debug)]
pub(super) enum Length {
    Char,
    Short,
    Int,
    Long,
}

impl Length {
    pub(super) const fn bits(self) -> u32 {
        match self {
            Length::Char => 8,
            Length::Short => 16,
            Length::Int => 32,
            Length::Long => 64,
        }
    }

    /// 下の `bits` ビット。
    pub(super) const fn unsigned(self, value: u64) -> u64 {
        let shift = 64_u32.saturating_sub(self.bits());
        value.wrapping_shl(shift).wrapping_shr(shift)
    }

    /// 下の `bits` ビットを符号の有る数として読んだ値。
    pub(super) const fn signed(self, value: u64) -> i64 {
        let shift = 64_u32.saturating_sub(self.bits());
        value.wrapping_shl(shift).cast_signed().wrapping_shr(shift)
    }
}

/// 一つの指定。
pub(super) struct Spec {
    pub(super) flags: Flags,
    pub(super) width: usize,
    pub(super) precision: Option<usize>,
    pub(super) length: Length,
    /// `%` と変換の文字の間に何も無い。
    pub(super) bare: bool,
    /// 幅か精度を引数から取る (`*`)。
    pub(super) starred: bool,
}

/// 書式の文字の読み口。
pub(super) struct Reader<'a> {
    pub(super) format: &'a [u8],
    pub(super) at: usize,
}

impl Reader<'_> {
    pub(super) fn peek(&self) -> Option<u8> {
        self.format.get(self.at).copied()
    }

    pub(super) fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at = self.at.saturating_add(1);
        Some(byte)
    }

    pub(super) fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        if found {
            self.at = self.at.saturating_add(1);
        }
        found
    }

    pub(super) fn number(&mut self) -> Result<usize, Unformatted> {
        let mut value = 0_usize;
        while let Some(digit @ b'0'..=b'9') = self.peek() {
            self.at = self.at.saturating_add(1);
            value = value.saturating_mul(10).saturating_add(usize::from(digit.saturating_sub(b'0')));
            if value > LIMIT {
                return Err(Unformatted::Long);
            }
        }
        Ok(value)
    }
}

/// `*` の引数 (int)。
pub(super) fn star<A: Arguments>(arguments: &mut A) -> Result<i64, Unformatted> {
    Ok(Length::Int.signed(arguments.integer().ok_or(Unformatted::Argument)?))
}

pub(super) fn size(value: u64) -> Result<usize, Unformatted> {
    usize::try_from(value).ok().filter(|value| *value <= LIMIT).ok_or(Unformatted::Long)
}

/// `%` の後ろの、変換の文字の前まで。
pub(super) fn spec<A: Arguments>(reader: &mut Reader<'_>, arguments: &mut A) -> Result<Spec, Unformatted> {
    let mut flags = Flags::default();
    let start = reader.at;
    loop {
        match reader.peek() {
            Some(b'-') => flags.left = true,
            Some(b'+') => flags.plus = true,
            Some(b' ') => flags.space = true,
            Some(b'#') => flags.alternate = true,
            Some(b'0') => flags.zero = true,
            _ => break,
        }
        reader.at = reader.at.saturating_add(1);
    }
    let width = if reader.eat(b'*') {
        // (負の幅は左寄せ)
        let given = star(arguments)?;
        flags.left |= given < 0;
        size(given.unsigned_abs())?
    } else {
        reader.number()?
    };
    let precision = if reader.eat(b'.') {
        if reader.eat(b'*') {
            // (負の精度は無いのと同じ)
            let given = star(arguments)?;
            u64::try_from(given).ok().map(size).transpose()?
        } else {
            Some(reader.number()?)
        }
    } else {
        None
    };
    let length = if reader.eat(b'h') {
        if reader.eat(b'h') { Length::Char } else { Length::Short }
    } else if reader.eat(b'l') {
        // (`l` も `ll` も 64 ビット)
        reader.eat(b'l');
        Length::Long
    } else if reader.eat(b'z') || reader.eat(b'j') || reader.eat(b't') || reader.eat(b'q') {
        Length::Long
    } else {
        Length::Int
    };
    let bare = reader.at == start;
    let starred = reader.format.get(start..reader.at).is_some_and(|written| written.contains(&b'*'));
    Ok(Spec { flags, width, precision, length, bare, starred })
}
