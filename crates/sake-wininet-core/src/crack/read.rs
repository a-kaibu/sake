//! URL_COMPONENTS と URL の読み取り。

use sake_text::{CodePoint, Wtf8};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::api::Call;

/// URL_COMPONENTS の 32 ビットの大きさ。
const SIZE: u32 = 60;
/// 部分ごとのポインタの欄の位置 (スキーム・ホスト・利用者・合言葉・道・付け足し)。長さの欄はその 4 後。
pub(super) const POINTERS: [u32; 6] = [4, 16, 28, 36, 44, 52];
/// INTERNET_SCHEME の欄の位置。
pub(super) const SCHEME_ID: u32 = 12;
/// ポートの欄の位置。
pub(super) const PORT: u32 = 24;

/// 部分ごとの求め方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Slot {
    /// 求めない (NULL で長さ 0)。
    Skip,
    /// URL の中を指すポインタで (NULL で長さが 0 でない)。
    Pointer,
    /// バッファに写して。長さは文字の数。
    Buffer(Va, u32),
}

impl Slot {
    /// ポインタで求めるか。
    #[must_use]
    pub(super) fn is_pointer(self) -> bool {
        self == Self::Pointer
    }

    /// 一文字以上を書けるバッファか。
    #[must_use]
    pub(super) const fn holds(self) -> bool {
        matches!(self, Self::Buffer(_, 1..))
    }

}

/// 読んだ URL_COMPONENTS。
#[derive(Debug, Clone, Copy)]
pub(super) struct Parts {
    /// 構造体の番地。
    pub at: Va,
    /// 部分ごとの求め方。
    pub slots: [Slot; 6],
}

impl Parts {
    /// `at` の構造体。大きさの欄が違えば `None`。
    ///
    /// # Errors
    ///
    /// 読めない番地。
    pub(super) fn read(guest: &mut Guest<'_>, at: Va) -> Result<Option<Self>, Halt> {
        if u32::from_le_bytes(guest.read(at)?) != SIZE {
            return Ok(None);
        }
        let mut slots = [Slot::Skip; 6];
        for (slot, offset) in slots.iter_mut().zip(POINTERS) {
            let pointer = u32::from_le_bytes(guest.read(field(at, offset))?);
            let length = u32::from_le_bytes(guest.read(field(at, offset.wrapping_add(4)))?);
            *slot = match (pointer, length) {
                (0, 0) => Slot::Skip,
                (0, _) => Slot::Pointer,
                _ => Slot::Buffer(Va::new(pointer), length),
            };
        }
        Ok(Some(Self { at, slots }))
    }

    /// 求め方が `test` の部分があるか。
    #[must_use]
    pub(super) fn has(&self, test: fn(Slot) -> bool) -> bool {
        self.slots.iter().any(|&slot| test(slot))
    }

    /// 付け足しを道と別に求めているか。A の関数は長さが 0 のバッファを求めていないものとする。
    #[must_use]
    pub(super) const fn extra_wanted(&self, wide: bool) -> bool {
        let [.., extra] = self.slots;
        match extra {
            Slot::Skip => false,
            Slot::Buffer(_, 0) => wide,
            Slot::Pointer | Slot::Buffer(..) => true,
        }
    }

    /// 長さが 0 でないバッファの頭に 0 を書く (A の関数)。
    ///
    /// # Errors
    ///
    /// 書けない番地。
    pub(super) fn clear(&self, guest: &mut Guest<'_>) -> Result<(), Halt> {
        for slot in self.slots {
            if let Slot::Buffer(place, 1..) = slot {
                guest.write(place, &[0])?;
            }
        }
        Ok(())
    }
}

/// 構造体の欄の番地。
#[must_use]
pub(super) const fn field(at: Va, offset: u32) -> Va {
    Va::new(at.get().wrapping_add(offset))
}

/// 呼び出しの URL (W は UTF-8 にする)。`length` が 0 でなければ、その文字の数までで、0 があれば 0 まで。
///
/// # Errors
///
/// 読めない番地。
pub(super) fn url(guest: &mut Guest<'_>, call: Call, wide: bool) -> Result<Vec<u8>, Halt> {
    let limit = match call.length {
        0 | u32::MAX => usize::MAX,
        length => sake_num::host_len(length),
    };
    if wide {
        let units = match guest.wide_string(call.url, limit)? {
            Some(units) => units,
            None => units_at(guest, call.url, limit)?,
        };
        return Ok(replaced(&units));
    }
    if let Some(bytes) = guest.c_string(call.url, limit)? {
        return Ok(bytes);
    }
    let mut bytes = vec![0; limit];
    guest.read_into(call.url, &mut bytes)?;
    Ok(bytes)
}

/// UTF-16 を UTF-8 にする。対になっていないサロゲートは U+FFFD (guest/crackurl4.golden)。
#[must_use]
pub(super) fn replaced(units: &[u16]) -> Vec<u8> {
    let chars = Wtf8::from_units(units).code_points().into_iter().map(|code| match code {
        CodePoint::Char(unit) => unit,
        CodePoint::Lone(_) => char::REPLACEMENT_CHARACTER,
    });
    chars.collect::<String>().into_bytes()
}

/// `at` からの `count` 個の UTF-16 の単位。
fn units_at(guest: &mut Guest<'_>, at: Va, count: usize) -> Result<Vec<u16>, Halt> {
    let mut units = Vec::new();
    let mut next = at.get();
    for _ in 0..count {
        units.push(u16::from_le_bytes(guest.read(Va::new(next))?));
        next = next.wrapping_add(2);
    }
    Ok(units)
}
