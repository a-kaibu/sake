//! 資源の表: 種類ごとに、名前か番号の付いた区画を並べる。

use super::{Defect, Name, NeError, Part, sector_at};
use crate::cursor::Cursor;

/// 資源の種類か名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Id {
    /// 番号 (最上位の印を除いた 15 ビット)。
    Number(u16),
    /// 名前。
    Name(Name),
}

/// 一つの資源。内容はファイルに残し、位置だけを持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource {
    /// 種類。
    pub kind: Id,
    /// 名前。
    pub name: Id,
    /// ファイルの中の始まり。
    pub start: usize,
    /// バイト数。長さは区画の幅へ切り上げて書かれ、最後の資源ではファイルの終わりを越えることがあるので、
    /// ファイルにある分だけにする。
    pub len: usize,
    /// 印 (動かせる・分け合える・先に読む・捨てる順)。
    pub flags: u16,
}

/// 種類か名前の欄 `value` を読む。最上位の印が無ければ、資源の表の頭からの名前の位置である。
///
/// # 契約
/// - 拒む: 名前がファイルの外なら `Truncated(Resources)`、空なら `Malformed(Name)`
/// - 後: 番号か名前 @test(resources_are_named_or_numbered)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 欄はどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize, u16) -> Result<Id, NeError>)]
fn id(file: &[u8], table: usize, value: u16) -> Result<Id, NeError> {
    if value & 0x8000 != 0 {
        return Ok(Id::Number(value & 0x7FFF));
    }
    let short = NeError::Truncated(Part::Resources);
    let Some(mut at) = Cursor::at(file, table.saturating_add(usize::from(value))) else { return Err(short) };
    let Some(name) = at.counted() else { return Err(short) };
    Ok(Id::Name(Name::new(name)?))
}

/// 資源の表を読む。
///
/// # 契約
/// - 拒む: 表か名前がファイルの外なら `Truncated(Resources)`、内容の始まりがファイルの外なら `Malformed(Resource)`
/// - 後: 表の順の資源で、内容はファイルの中にある @test(resources_are_named_or_numbered) @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], usize) -> Result<Vec<Resource>, NeError>)]
pub(super) fn read(file: &[u8], table: usize) -> Result<Vec<Resource>, NeError> {
    let short = NeError::Truncated(Part::Resources);
    let Some(mut at) = Cursor::at(file, table) else { return Err(short) };
    let Some(shift) = at.word() else { return Err(short) };
    let mut found = Vec::new();
    loop {
        let Some(kind) = at.word() else { return Err(short) };
        if kind == 0 {
            return Ok(found);
        }
        let kind = id(file, table, kind)?;
        let Some(count) = at.word() else { return Err(short) };
        // 読み込みの手配の場所 (ファイルでは 0)。
        if at.double().is_none() {
            return Err(short);
        }
        for _ in 0..count {
            let Some(row) = row(&mut at) else { return Err(short) };
            let (start, len) = span(file.len(), row.sector, row.sectors, shift)?;
            found.push(Resource { kind: kind.clone(), name: id(file, table, row.name)?, start, len, flags: row.flags });
        }
    }
}

/// 資源の一行。
struct Row {
    sector: u16,
    sectors: u16,
    flags: u16,
    name: u16,
}

/// 資源の一行を読む。
///
/// # 契約
/// - 拒む: 足りなければ `None`
/// - 後: 位置・長さ・印・名前の欄 @test(resources_are_named_or_numbered)
/// - 変える: at
fn row(at: &mut Cursor<'_>) -> Option<Row> {
    let row = Row { sector: at.word()?, sectors: at.word()?, flags: at.word()?, name: at.word()? };
    // 読み込んだ後のハンドルと使っている数 (ファイルでは 0)。
    at.double()?;
    Some(row)
}

/// 区画の番号と数の、長さ `file` のファイルの中の範囲 (始まりとバイト数)。
///
/// # 契約
/// - 拒む: 始まりがファイルの外なら `Malformed(Resource)`
/// - 後: 始まりと、ファイルの終わりまでに切ったバイト数 @kani(resource_spans_stay_in_the_file)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号と幅はどの値でも (外なら Err で返す)
#[flux_rs::spec(fn(usize, u16, u16, u16) -> Result<(usize, usize), NeError>)]
pub(super) fn span(file: usize, sector: u16, sectors: u16, shift: u16) -> Result<(usize, usize), NeError> {
    let bad = NeError::Malformed(Defect::Resource);
    let Some(start) = sector_at(sector, shift) else { return Err(bad) };
    let Some(len) = sector_at(sectors, shift) else { return Err(bad) };
    let Some(left) = file.checked_sub(start) else { return Err(bad) };
    Ok((start, len.min(left)))
}
