//! 文を読み進める。

use super::super::{MONTHS, WEEKDAYS};
use super::{Reading, blank};

/// 曜日か月の名前の表。
#[derive(Clone, Copy)]
pub(super) enum Table {
    Weekdays,
    Months,
}

impl Reading<'_> {
    pub(super) fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    pub(super) const fn advance(&mut self, by: usize) {
        self.at = self.at.saturating_add(by);
    }

    pub(super) fn take(&mut self, wanted: u8) -> Option<()> {
        (self.peek() == Some(wanted)).then(|| self.advance(1))
    }

    pub(super) fn blank_next(&self) -> bool {
        self.peek().is_some_and(blank)
    }

    pub(super) fn skip_blanks(&mut self) {
        while self.blank_next() {
            self.advance(1);
        }
    }

    /// 文の終わりか空白 (秒・分・年の欄は何も読まずに成り立つ)。
    pub(super) fn ends_field(&self) -> bool {
        self.peek().is_none() || self.blank_next()
    }

    pub(super) fn sign(&mut self) -> Option<u8> {
        let sign = self.peek().filter(|&byte| byte == b'+' || byte == b'-')?;
        self.advance(1);
        Some(sign)
    }

    pub(super) fn digit(&mut self) -> Option<i32> {
        let digit = self.peek().filter(u8::is_ascii_digit)?;
        self.advance(1);
        Some(i32::from(digit.saturating_sub(b'0')))
    }

    /// `width` 桁までの数字と、読んだ桁の数。
    pub(super) fn digits(&mut self, width: u32) -> (u32, i32) {
        let mut read = 0;
        let mut value = 0_i32;
        while read < width {
            let Some(digit) = self.digit() else { break };
            value = value.saturating_mul(10).saturating_add(digit);
            read = u32::saturating_add(read, 1);
        }
        (read, value)
    }

    /// 1 桁以上 `width` 桁以下で、`most` 以下の数。
    pub(super) fn number(&mut self, width: u32, most: i32) -> Option<i32> {
        let (read, value) = self.digits(width);
        (read > 0 && value <= most).then_some(value)
    }

    /// 1 以上の [`Reading::number`]。
    pub(super) fn counted(&mut self, width: u32, most: i32) -> Option<i32> {
        self.number(width, most).filter(|&value| value > 0)
    }

    /// 年の部分: 符号も桁の数に入り、符号だけでもよい (0)。
    pub(super) fn signed(&mut self, width: u32) -> Option<i32> {
        let sign = self.sign();
        let (read, value) = self.digits(width.saturating_sub(u32::from(sign.is_some())));
        if sign.is_none() && read == 0 {
            return None;
        }
        Some(if sign == Some(b'-') { value.saturating_neg() } else { value })
    }

    /// `length` バイトが名前の先頭と大文字小文字を除いて同じか。
    pub(super) fn starts_with(&mut self, name: &str, length: usize) -> bool {
        let Some(text) = self.text.get(self.at..self.at.saturating_add(length)) else { return false };
        let found = name.as_bytes().get(..length).is_some_and(|wanted| text.eq_ignore_ascii_case(wanted));
        if found {
            self.advance(length);
        }
        found
    }

    /// 曜日や月の名前の番号。全体を先に調べ、次に先頭の三文字。
    pub(super) fn name(&mut self, table: Table) -> Option<i32> {
        let names: &[&str] = match table {
            Table::Weekdays => &WEEKDAYS,
            Table::Months => &MONTHS,
        };
        for full in [true, false] {
            let mut number = 0_i32;
            for name in names {
                if self.starts_with(name, if full { name.len() } else { 3 }) {
                    return Some(number);
                }
                number = number.saturating_add(1);
            }
        }
        None
    }
}
