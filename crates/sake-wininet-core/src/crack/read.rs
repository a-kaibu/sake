//! URL_COMPONENTS と URL の読み取り。

use sake_text::{CodePoint, Wtf8};
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::api::Call;
use crate::WininetCase;

/// 番地の幅ごとの URL_COMPONENTS の形。部分の並びはスキーム・ホスト・利用者・合言葉・道・付け足し。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Layout {
    /// 構造体の大きさ (dwStructSize)。
    pub size: u32,
    /// 部分ごとのポインタの欄の位置。
    pub pointers: [u32; 6],
    /// 部分ごとの長さの欄の位置。
    pub lengths: [u32; 6],
    /// INTERNET_SCHEME の欄の位置。
    pub scheme_id: u32,
    /// ポートの欄の位置。
    pub port: u32,
}

/// 32 ビットのプログラムの形。
const NARROW: Layout = Layout { size: 60, pointers: [4, 16, 28, 36, 44, 52], lengths: [8, 20, 32, 40, 48, 56], scheme_id: 12, port: 24 };
/// x64 のプログラムの形。
const WIDE: Layout = Layout { size: 104, pointers: [8, 24, 40, 56, 72, 88], lengths: [16, 32, 48, 64, 80, 96], scheme_id: 20, port: 36 };

/// 番地の欄の値 `address` のバイト (番地の幅だけ書く)。
pub(super) fn pointer_bytes(width: Word, address: u32) -> Vec<u8> {
    let bytes = u64::from(address).to_le_bytes();
    bytes.iter().copied().take(sake_num::host_len(width.size())).collect()
}

/// `at` の番地の欄。
///
/// # Errors
///
/// 読めない番地と、4 GiB 以上の番地。
fn pointer_at(guest: &mut Guest<'_>, width: Word, at: Va) -> Result<u32, Halt> {
    let low = u32::from_le_bytes(guest.read(at)?);
    if width == Word::Wide && u32::from_le_bytes(guest.read(field(at, 4))?) != 0 {
        return Err(Halt::Refused(WininetCase::UnreadableText.into()));
    }
    Ok(low)
}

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
    /// 呼んだプログラムの番地の幅。
    pub width: Word,
    /// その幅の構造体の形。
    pub layout: &'static Layout,
    /// 部分ごとの求め方。
    pub slots: [Slot; 6],
}

impl Parts {
    /// `at` の構造体。大きさの欄が違えば `None`。
    ///
    /// # Errors
    ///
    /// 読めない番地。
    pub(super) fn read(guest: &mut Guest<'_>, at: Va, width: Word) -> Result<Option<Self>, Halt> {
        let layout = match width {
            Word::Narrow => &NARROW,
            Word::Wide => &WIDE,
        };
        if u32::from_le_bytes(guest.read(at)?) != layout.size {
            return Ok(None);
        }
        let mut slots = [Slot::Skip; 6];
        for (slot, (offset, length_offset)) in slots.iter_mut().zip(layout.pointers.into_iter().zip(layout.lengths)) {
            let pointer = pointer_at(guest, width, field(at, offset))?;
            let length = u32::from_le_bytes(guest.read(field(at, length_offset))?);
            *slot = match (pointer, length) {
                (0, 0) => Slot::Skip,
                (0, _) => Slot::Pointer,
                _ => Slot::Buffer(Va::new(pointer), length),
            };
        }
        Ok(Some(Self { at, width, layout, slots }))
    }

    /// 求め方が `test` の部分があるか。
    #[must_use]
    pub(super) fn has(&self, test: fn(Slot) -> bool) -> bool {
        self.slots.iter().any(|&slot| test(slot))
    }

    /// 付け足しを道と別に求めているか。A の関数は長さが 0 のバッファを求めていないものとする。
    #[must_use]
    pub(super) const fn extra_wanted(&self, kind: Encoding) -> bool {
        let [.., extra] = self.slots;
        match extra {
            Slot::Skip => false,
            Slot::Buffer(_, 0) => matches!(kind, Encoding::Wide),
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
pub(super) fn url(guest: &mut Guest<'_>, call: Call) -> Result<Vec<u8>, Halt> {
    let limit = match call.length {
        0 | u32::MAX => usize::MAX,
        length => sake_num::host_len(length),
    };
    if call.kind == Encoding::Wide {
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
