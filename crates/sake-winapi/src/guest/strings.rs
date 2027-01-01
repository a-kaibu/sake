//! ゲストの 0 で終わる列と、短い列の読み出し。

use super::{Guest, Va};
use crate::step::Halt;

/// 文字列を読むとき最初に確保する単位の数。引数がこれに収まれば取り直しが起きない。
const TYPICAL_UNITS: usize = 64;

/// 短い列の置き場。128 単位まではヒープを使わない (よく呼ぶ関数の文字列の読み書きに使う)。
pub type Short<T> = smallvec::SmallVec<[T; 128]>;

impl Guest<'_> {
    /// `at` の 0 で終わるバイトの並びを、0 を含めずに読む。`limit` バイトまでに 0 が無ければ `None`。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn c_string(&mut self, at: Va, limit: usize) -> Result<Option<Vec<u8>>, Halt> {
        let capacity = limit.min(TYPICAL_UNITS);
        let mut units: Vec<u8> = Vec::with_capacity(capacity);
        Ok(self.terminated::<u8>(at, limit, &mut units)?.then_some(units))
    }

    /// [`Guest::c_string`] を短い列の置き場へ読む。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn short_c_string(&mut self, at: Va, limit: usize) -> Result<Option<Short<u8>>, Halt> {
        let mut bytes = Short::new();
        Ok(self.terminated::<u8>(at, limit, &mut bytes)?.then_some(bytes))
    }

    /// `at` の 0 で終わる UTF-16 の単位の並びを、0 を含めずに読む。`limit` 単位までに 0 が無ければ `None`。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn wide_string(&mut self, at: Va, limit: usize) -> Result<Option<Vec<u16>>, Halt> {
        let capacity = limit.min(TYPICAL_UNITS);
        let mut units: Vec<u16> = Vec::with_capacity(capacity);
        Ok(self.terminated::<u16>(at, limit, &mut units)?.then_some(units))
    }

    /// [`Guest::read_vec`] を短い列の置き場へ読む。収まれば置き場へ直に読み、長ければ読めた分だけ置き場を伸ばす。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn short_vec(&mut self, at: Va, len: usize) -> Result<Short<u8>, Halt> {
        let mut bytes = Short::new();
        if len > bytes.inline_size() {
            return Ok(Short::from_vec(self.read_vec(at, len)?));
        }
        bytes.resize(len, 0);
        self.read_into(at, &mut bytes)?;
        Ok(bytes)
    }

    /// [`Guest::c_string`] を短い列の置き場へ読む (長さの上限なし)。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn short_string(&mut self, at: Va) -> Result<Option<Short<u8>>, Halt> {
        let mut bytes = Short::new();
        Ok(self.terminated::<u8>(at, usize::MAX, &mut bytes)?.then_some(bytes))
    }

    /// [`Guest::wide_string`] を短い列の置き場へ読む (長さの上限なし)。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn short_wide_string(&mut self, at: Va) -> Result<Option<Short<u16>>, Halt> {
        let mut units = Short::new();
        Ok(self.terminated::<u16>(at, usize::MAX, &mut units)?.then_some(units))
    }

    /// `at` の 0 で終わる並びを `units` へ足し、0 を見つけたかを答える。一つずつ読むので、0 の後ろのバイトには触れない。
    fn terminated<T: Unit>(&mut self, at: Va, limit: usize, units: &mut impl Extend<T>) -> Result<bool, Halt> {
        let mut next = at.get();
        for _ in 0..limit {
            let unit = T::read(self, Va::new(next))?;
            if unit == T::default() {
                return Ok(true);
            }
            units.extend(core::iter::once(unit));
            next = next.wrapping_add(T::SIZE);
        }
        Ok(false)
    }
}

/// 0 で終わる並びの一つ。
trait Unit: Copy + Default + PartialEq {
    /// バイトの数。
    const SIZE: u32;

    /// `at` の一つ。
    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt>;
}

impl Unit for u8 {
    const SIZE: u32 = 1;

    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt> {
        let [byte] = guest.read(at)?;
        Ok(byte)
    }
}

impl Unit for u16 {
    const SIZE: u32 = 2;

    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt> {
        guest.read(at).map(Self::from_le_bytes)
    }
}
