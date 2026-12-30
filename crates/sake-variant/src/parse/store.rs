//! 読んだ数字の溜め方。

use super::*;

/// 十進の桁の入れ物。
#[derive(Debug, Default)]
pub(super) struct Store {
    /// 入る桁の数。
    pub(super) room: usize,
    /// 入れた桁。
    pub(super) digits: Vec<u8>,
    /// 10 の冪。
    pub(super) power: i32,
    /// 整数の部分の桁を捨てたか (後の 0 も数える)。
    pub(super) dropped: bool,
    /// 0 でない桁を捨てたか。
    pub(super) inexact: bool,
}

impl Store {
    /// 桁 `digit` を足す。`fraction` は点の後か。
    ///
    /// # 契約
    /// - 後: 入れる数は `room` まで。先頭の 0 は入れず、点の後なら冪を下げる。入らない整数の桁は冪を上げる @kani(oleaut_parse_store)
    pub(super) fn push(&mut self, digit: u8, fraction: bool) {
        let leading = self.digits.is_empty() && digit == 0 && (fraction || !self.dropped);
        if !leading && self.digits.len() < self.room {
            self.digits.push(digit);
        } else if !leading {
            self.inexact |= digit != 0;
            if !fraction {
                self.dropped = true;
                self.power = self.power.saturating_add(1);
            }
            return;
        }
        if fraction {
            self.power = self.power.saturating_sub(1);
        }
    }

    /// 終わりの 0 を冪へ移した時の、(書く桁, cDig, nPwr10)。
    ///
    /// # 契約
    /// - 後: 桁が無ければ 0 一つ。cDig は 1 以上で、書く桁は縮めない @kani(oleaut_parse_store)
    pub(super) fn finish(mut self) -> (Vec<u8>, u32, i32) {
        if self.digits.is_empty() {
            self.digits.push(0);
        }
        let mut zeros = 0i32;
        // 先頭の桁は、0 でも cDig に数える。
        for &digit in self.digits.iter().skip(1).rev() {
            if digit != 0 {
                break;
            }
            zeros = zeros.saturating_add(1);
        }
        let count = length(&self.digits).saturating_sub(zeros).cast_unsigned();
        let power = self.power.saturating_add(zeros);
        (self.digits, count, power)
    }
}

/// 読み方の限り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// 許す書き方の旗 (`NUMPRS_`)。
    pub allowed: u32,
    /// 入れる桁の数。
    pub room: u32,
}
