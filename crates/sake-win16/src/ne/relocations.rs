//! セグメントの再配置の表: どこへ、何の番地を書くか。
//!
//! 足し込みでない再配置は、同じ相手を書く場所をセグメントの中の鎖でつなぐ (場所の 2 バイトが次の場所を指し、0xFFFF で
//! 終わる)。ここで鎖を全てたどって場所の並びにするので、書き込む側は鎖を知らなくてよい。場所どうしは重ならない: 重なる
//! 鎖は、先の書き込みが次の場所を壊す。

use super::{Defect, Entries, Far, Name, NeError, Part, SegmentNumber, entries, names};
use crate::cursor::Cursor;

/// 書くもの (番地のどの部分か)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// 位置の下のバイト。
    LowByte,
    /// セレクター (16 ビット)。
    Segment,
    /// 位置とセレクター (32 ビット、位置が先)。
    Far,
    /// 位置 (16 ビット)。
    Offset,
}

impl Source {
    /// 書くバイト数。
    ///
    /// # 契約
    /// - 後: 1、2、4 のどれか @kani(sites_never_overlap)
    #[flux_rs::spec(fn(Self) -> usize{v: 1 <= v && v <= 4})]
    #[must_use]
    pub const fn width(self) -> usize {
        match self {
            Source::LowByte => 1,
            Source::Segment | Source::Offset => 2,
            Source::Far => 4,
        }
    }
}

/// 浮動小数点の命令の種類 (OS の再配置)。コプロセッサの無い機械で、命令を割り込みの形へ書き換える場所の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coprocessor {
    /// DS を使う命令 (`FIARQQ`・`FJARQQ`)。
    Ds,
    /// SS を使う命令 (`FISRQQ`・`FJSRQQ`)。
    Ss,
    /// CS を使う命令 (`FICRQQ`・`FJCRQQ`)。
    Cs,
    /// ES を使う命令 (`FIERQQ`)。
    Es,
    /// セグメントの指定の無い命令 (`FIDRQQ`)。
    Plain,
    /// FWAIT (`FIWRQQ`)。
    Wait,
}

/// 書く番地の相手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// このイメージの中の動かない場所。
    Internal(Far),
    /// このイメージの入口の序数 (動かせるセグメントの関数)。
    Entry(u16),
    /// 他のモジュールの序数。
    Ordinal {
        /// 参照するモジュールの並び ([`super::Image::modules`]) の位置 (0 から)。
        module: usize,
        /// 序数。
        ordinal: u16,
    },
    /// 他のモジュールの名前。
    Named {
        /// 参照するモジュールの並び ([`super::Image::modules`]) の位置 (0 から)。
        module: usize,
        /// 名前。
        name: Name,
    },
    /// 浮動小数点の命令。
    Coprocessor(Coprocessor),
}

/// 一つの再配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relocation {
    /// 書くもの。
    pub source: Source,
    /// 相手。
    pub target: Target,
    /// 今の内容へ足すか。足さないなら置き換える。
    pub additive: bool,
    /// 書く場所 (セグメントの中の位置、鎖の順)。どれも [`Source::width`] バイトがセグメントの中にある。
    pub sites: Vec<u16>,
}

/// 再配置の相手の範囲。
pub(super) struct Limits<'a> {
    /// セグメントの数。
    pub(super) segments: u16,
    /// 入口。
    pub(super) entries: &'a Entries,
    /// 参照するモジュールの数。
    pub(super) modules: u16,
    /// ファイル。
    pub(super) file: &'a [u8],
    /// import する名前の表の位置。
    pub(super) import_table: usize,
}

/// 再配置の表を読む。`at` は表の頭、`contents` は割り当てる大きさのセグメントの内容。
///
/// # 契約
/// - 拒む: 表が途中で終われば `Truncated(Relocations)`、相手・場所・書き方が無ければ `Malformed`
/// - 後: 表の順の再配置で、場所は全て `contents` の中にあり、足し込みでないものどうしは重ならない @test(a_written_file_reads_back) @test(chains_that_meet_are_refused)
/// - 変える: at
/// - 失敗: 変えうる at — 読めた所まで進む
///
/// 篩型で絞らない: 欄はファイルのバイトのまま (合わなければ Err で返す)
#[flux_rs::spec(fn(&mut Cursor, &[u8], &Limits) -> Result<Vec<Relocation>, NeError>)]
pub(super) fn read(at: &mut Cursor<'_>, contents: &[u8], limits: &Limits<'_>) -> Result<Vec<Relocation>, NeError> {
    let short = NeError::Truncated(Part::Relocations);
    let Some(count) = at.word() else { return Err(short) };
    let mut taken = vec![false; contents.len()];
    let mut found = Vec::new();
    for _ in 0..count {
        let Some(row) = row(at) else { return Err(short) };
        let target = target(&row, limits)?;
        let source = source(row.source)?;
        let additive = row.flags & 4 != 0;
        let single = additive || matches!(target, Target::Coprocessor(_));
        let sites = if single { vec![inside(contents, row.offset, source)?] } else { chain(contents, &mut taken, row.offset, source)? };
        found.push(Relocation { source, target, additive, sites });
    }
    Ok(found)
}

/// 再配置の一行。
struct Row {
    source: u8,
    flags: u8,
    offset: u16,
    first: u16,
    second: u16,
}

/// 再配置の一行を読む。
///
/// # 契約
/// - 拒む: 足りなければ `None`
/// - 後: 書き方・印・場所・相手の二つの欄 @test(a_written_file_reads_back)
/// - 変える: at
fn row(at: &mut Cursor<'_>) -> Option<Row> {
    Some(Row { source: at.byte()?, flags: at.byte()?, offset: at.word()?, first: at.word()?, second: at.word()? })
}

/// 書き方の番号。
///
/// # 契約
/// - 拒む: 仕様に無い番号なら `Malformed(RelocationSource)`
/// - 後: 番号の書き方 @test(a_written_file_reads_back)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (無ければ Err で返す)
#[flux_rs::spec(fn(u8) -> Result<Source, NeError>)]
const fn source(number: u8) -> Result<Source, NeError> {
    match number & 0x0F {
        0 => Ok(Source::LowByte),
        2 => Ok(Source::Segment),
        3 => Ok(Source::Far),
        5 => Ok(Source::Offset),
        _ => Err(NeError::Malformed(Defect::RelocationSource)),
    }
}

/// 参照するモジュールの番号 (1 から) を並びの位置にする。
///
/// # 契約
/// - 拒む: 0 か、数より大きければ `Malformed(RelocationTarget)`
/// - 後: 並びの位置 (0 から) @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (無ければ Err で返す)
#[flux_rs::spec(fn(u16, u16) -> Result<usize, NeError>)]
fn module(number: u16, count: u16) -> Result<usize, NeError> {
    match usize::from(number).checked_sub(1) {
        Some(at) if number <= count => Ok(at),
        Some(_) | None => Err(NeError::Malformed(Defect::RelocationTarget)),
    }
}

/// 相手を読む。
///
/// # 契約
/// - 拒む: 相手のセグメント・入口・モジュール・名前・浮動小数点の種類が無ければ、その理由
/// - 後: イメージの中にあることを確かめた相手 @test(a_written_file_reads_back) @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない
fn target(row: &Row, limits: &Limits<'_>) -> Result<Target, NeError> {
    match row.flags & 3 {
        0 => match row.first & 0xFF {
            // 動かせるセグメントは、番号の代わりに 0xFF、位置の代わりに入口の序数を書く。
            0xFF => Ok(Target::Entry(entries::known(limits.entries, row.second)?)),
            number => Ok(Target::Internal(Far { segment: SegmentNumber::new(number, limits.segments)?, offset: row.second })),
        },
        1 => Ok(Target::Ordinal { module: module(row.first, limits.modules)?, ordinal: row.second }),
        2 => Ok(Target::Named { module: module(row.first, limits.modules)?, name: names::imported(limits.file, limits.import_table, row.second)? }),
        _ => Ok(Target::Coprocessor(match row.first {
            1 => Coprocessor::Ds,
            2 => Coprocessor::Ss,
            3 => Coprocessor::Cs,
            4 => Coprocessor::Es,
            5 => Coprocessor::Plain,
            6 => Coprocessor::Wait,
            _ => return Err(NeError::Malformed(Defect::RelocationTarget)),
        })),
    }
}

/// 一つだけの場所。
///
/// # 契約
/// - 拒む: 書くバイトがセグメントの外なら `Malformed(RelocationSite)`
/// - 後: `offset` のまま @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (外なら Err で返す)
#[flux_rs::spec(fn(&[u8], u16, Source) -> Result<u16, NeError>)]
fn inside(contents: &[u8], offset: u16, source: Source) -> Result<u16, NeError> {
    let start = usize::from(offset);
    match contents.get(start..start.saturating_add(source.width())) {
        Some(_) => Ok(offset),
        None => Err(NeError::Malformed(Defect::RelocationSite)),
    }
}

/// `first` から鎖をたどって、書く場所を並べる。通ったバイトを `taken` に印す。
///
/// # 契約
/// - 拒む: 場所がセグメントの外か、印の付いたバイトに重なれば (輪になった鎖を含む) `Malformed(RelocationSite)`
/// - 後: 鎖の順の場所で、互いに重ならない @kani(sites_never_overlap) @test(chains_that_meet_are_refused)
/// - 変える: taken
/// - 失敗: 変えうる taken — たどった所まで印す
///
/// 篩型で絞らない: 位置はどの値でも (外なら Err で返す)
#[flux_rs::spec(fn(&[u8], &mut [bool], u16, Source) -> Result<Vec<u16>, NeError>)]
pub(super) fn chain(contents: &[u8], taken: &mut [bool], first: u16, source: Source) -> Result<Vec<u16>, NeError> {
    let bad = NeError::Malformed(Defect::RelocationSite);
    // 次の場所を 2 バイトで書くので、1 バイトだけ書く場所も 2 バイトを使う。
    let width = source.width().max(2);
    let mut sites = Vec::new();
    let mut site = first;
    loop {
        let start = usize::from(site);
        let Some(mut at) = Cursor::at(contents, start) else { return Err(bad) };
        let Some(next) = at.word() else { return Err(bad) };
        let Some(marks) = taken.get_mut(start..start.saturating_add(width)) else { return Err(bad) };
        for mark in marks {
            if *mark {
                return Err(bad);
            }
            *mark = true;
        }
        sites.push(site);
        if next == 0xFFFF {
            return Ok(sites);
        }
        site = next;
    }
}
