//! 入口の表: 序数から、外へ見せる関数の場所を引く。

use super::{Defect, Far, NeError, Part, SegmentNumber};
use crate::cursor::Cursor;

/// 入口の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 動かないセグメントの中。
    Fixed(Far),
    /// 動かせるセグメントの中 (呼び出しは読み込みの手配を通る)。
    Moveable(Far),
    /// 番地でない定数 (印 0xFE)。
    Constant(u16),
}

/// 一つの入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 指すもの。
    pub place: Place,
    /// 外のモジュールへ見せるか。
    pub exported: bool,
    /// 自動データを全ての実体で分け合う DLL の入口か (入口のコードが DS を積み替える)。
    pub shared_data: bool,
}

/// 序数 (1 から) ごとの入口。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entries {
    /// 序数 1 からの並び。使っていない序数は `None`。
    slots: Vec<Option<Entry>>,
}

impl Entries {
    /// 序数 `ordinal` の入口。
    ///
    /// # 契約
    /// - 拒む: 序数が 0、表の外、または使っていない番号なら `None`
    /// - 後: 序数 `ordinal` の入口 @test(entries_are_numbered_across_bundles)
    ///
    /// 篩型で絞らない: 序数はどの値でも (無ければ None で返す)
    #[flux_rs::spec(fn(&Self, u16) -> Option<Entry>)]
    #[must_use]
    pub fn get(&self, ordinal: u16) -> Option<Entry> {
        let at = usize::from(ordinal).checked_sub(1)?;
        *self.slots.get(at)?
    }

    /// 使っている序数の入口 (序数の順)。
    ///
    /// # 契約
    /// - 後: 使っている全ての序数の入口 @test(entries_are_numbered_across_bundles)
    pub fn iter(&self) -> impl Iterator<Item = Entry> {
        self.slots.iter().filter_map(|slot| *slot)
    }

    /// 使っている最も大きい序数以上の、表の長さ。
    ///
    /// # 契約
    /// - 後: 序数の表の長さ (使っていない序数を含む) @test(entries_are_numbered_across_bundles)
    ///
    /// 篩型で絞らない: 長さは表のまま
    #[flux_rs::spec(fn(&Self) -> usize)]
    #[must_use]
    pub const fn count(&self) -> usize {
        self.slots.len()
    }
}

/// 入口の表を読む。表は、同じセグメントの入口をまとめた束の並びで、数が 0 の束で終わる。
///
/// # 契約
/// - 拒む: 表が途中で終われば `Truncated(EntryTable)`、無いセグメントを指せば `Malformed(SegmentNumber)`
/// - 後: 序数の順の入口で、指すセグメントは `segments` 個の一つ @test(entries_are_numbered_across_bundles)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置と長さはどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize, u16, u16) -> Result<Entries, NeError>)]
pub(super) fn read(file: &[u8], table: usize, len: u16, segments: u16) -> Result<Entries, NeError> {
    let short = NeError::Truncated(Part::EntryTable);
    let mut slots = Vec::new();
    // 入口を持たないファイルは、長さが 0 で、終わりの束も持たない。
    if len == 0 {
        return Ok(Entries { slots });
    }
    let Some(mut whole) = Cursor::at(file, table) else { return Err(short) };
    let Some(bytes) = whole.bytes(usize::from(len)) else { return Err(short) };
    let Some(mut at) = Cursor::at(bytes, 0) else { return Err(short) };
    loop {
        let Some(count) = at.byte() else { return Err(short) };
        if count == 0 {
            return Ok(Entries { slots });
        }
        let Some(indicator) = at.byte() else { return Err(short) };
        for _ in 0..count {
            slots.push(entry(&mut at, indicator, segments)?);
        }
    }
}

/// 束の印 `indicator` の形の、一つの入口。
///
/// # 契約
/// - 拒む: 途中で終われば `Truncated(EntryTable)`、無いセグメントを指せば `Malformed(SegmentNumber)`
/// - 後: 印が 0 なら使っていない序数の `None`、そうでなければ入口 @test(entries_are_numbered_across_bundles)
/// - 変える: at
/// - 失敗: 変えうる at — 読めた所まで進む
///
/// 篩型で絞らない: 印はどの値でも (無いセグメントなら Err で返す)
#[flux_rs::spec(fn(&mut Cursor, u8, u16) -> Result<Option<Entry>, NeError>)]
fn entry(at: &mut Cursor<'_>, indicator: u8, segments: u16) -> Result<Option<Entry>, NeError> {
    let short = NeError::Truncated(Part::EntryTable);
    if indicator == 0 {
        return Ok(None);
    }
    let Some(flags) = at.byte() else { return Err(short) };
    let place = if indicator == 0xFF {
        // 読み込みの手配の命令 (INT 3Fh)、セグメントの番号、位置。
        if at.word().is_none() {
            return Err(short);
        }
        let Some(number) = at.byte() else { return Err(short) };
        let segment = SegmentNumber::new(u16::from(number), segments)?;
        let Some(offset) = at.word() else { return Err(short) };
        Place::Moveable(Far { segment, offset })
    } else {
        let Some(offset) = at.word() else { return Err(short) };
        if indicator == 0xFE {
            Place::Constant(offset)
        } else {
            Place::Fixed(Far { segment: SegmentNumber::new(u16::from(indicator), segments)?, offset })
        }
    };
    Ok(Some(Entry { place, exported: flags & 1 != 0, shared_data: flags & 2 != 0 }))
}

/// 相手の入口が無い序数の失敗。
///
/// # 契約
/// - 拒む: 序数の入口が無ければ `Malformed(RelocationTarget)`
/// - 後: 序数 `ordinal` の入口があることを確かめた序数 @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 序数はどの値でも (無ければ Err で返す)
#[flux_rs::spec(fn(&Entries, u16) -> Result<u16, NeError>)]
pub(super) fn known(entries: &Entries, ordinal: u16) -> Result<u16, NeError> {
    match entries.get(ordinal) {
        Some(_) => Ok(ordinal),
        None => Err(NeError::Malformed(Defect::RelocationTarget)),
    }
}

#[cfg(test)]
impl Entries {
    /// 並びから作る (試験だけ)。
    pub(crate) const fn from_slots(slots: Vec<Option<Entry>>) -> Entries {
        Entries { slots }
    }
}
