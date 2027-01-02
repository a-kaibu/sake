//! 文字の組み立て: 書体の GSUB の表のうち、頼まれなくても働く特徴 (結合文字の合成 ccmp と、合字 liga) と、GPOS の詰め幅 (kern) を harfrust で掛ける。
//!
//! 入力は文字でなくグリフの番号の並び。文字からグリフを選ぶ規則 (記号の合成、異体字の選択、ZWJ) は Windows 実機で測ったもので HarfBuzz の
//! 正規化とは違うので、呼ぶ側が決める。harfrust には、番号 `n` のグリフを 16 面の私用の文字 U+10'0000+n として渡し、その文字を番号 `n` に
//! 割り当てる cmap と書体の GSUB か GPOS、GDEF の表だけを持つ書体を組んで読ませる。私用の文字には分解・結合の組・省ける文字の性質が無く、harfrust の正規化は何も変えない。
//!
//! Windows 実機 (guest/dwlines.golden) で、一行に収まる書体の並びごとに ccmp と liga の置き換えを掛ける。送り幅と位置は返さない
//! (呼ぶ側が Windows と同じ式で、書体の設計の寸法から求める)。詰め幅は [`kerned`] が設計の単位で返す。

#[cfg(flux)]
extern crate flux_core;

mod begins;
mod legacy;
mod position;
pub use begins::begins_pair;
pub use legacy::legacy_pairs;
pub use position::{Horizontal, Placed, placed};

use harfrust::font::{Blob, Font};
use harfrust::{Buffer, BufferFlags, ClusterLevel, Direction, Feature, ShapeOptions, ShaperFont, Script, Tag};

/// 並びの中の一つのグリフ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// グリフの番号。
    pub glyph: u16,
    /// 元の文字の数。前のグリフと同じ文字から作られたグリフは 0。
    pub points: usize,
}

/// 番号 0 のグリフを渡す文字。下の 16 ビットは 0。
const FIRST: u32 = 0x10_0000;

/// harfrust が左から右の並びに初めから掛ける GSUB の特徴のうち、掛けないもの。
const UNWANTED: [&[u8; 4]; 12] = [b"rvrn", b"ltra", b"ltrm", b"locl", b"rlig", b"calt", b"clig", b"rclt", b"rand", b"frac", b"numr", b"dnom"];

/// ビッグエンディアンの 16 ビットの数の並びを `made` の後ろに足す。
///
/// # 契約
/// - 後: 数の順の 2 バイトずつを足す @test(letters_are_joined_and_split)
#[flux_rs::spec(fn(&mut Vec<u8>, &[u16]))]
fn put(made: &mut Vec<u8>, words: &[u16]) {
    for word in words {
        made.extend_from_slice(&word.to_be_bytes());
    }
}

/// 番号 `n` のグリフを文字 [`FIRST`]+n に割り当てる cmap の表 (形式 12)。
///
/// # 契約
/// - 後: プラットフォーム 3・符号化 10 の、[`FIRST`] から 65536 文字を 0 からの番号にする一つの区間 @test(letters_are_joined_and_split)
fn numbering() -> Vec<u8> {
    let mut made = Vec::new();
    // 版 0、表は一つ: プラットフォーム 3、符号化 10、位置 12。
    put(&mut made, &[0, 1, 3, 10, 0, 12]);
    // 形式 12、長さ 28、言語 0、区間は一つ。
    put(&mut made, &[12, 0, 0, 28, 0, 0, 0, 1]);
    for word in [FIRST, FIRST | 0xFFFF, 0] {
        made.extend_from_slice(&word.to_be_bytes());
    }
    made
}

/// cmap と maxp と、`others` の表だけを持つ書体のファイル。
///
/// # 契約
/// - 拒む: 全体が 32 ビットの長さに収まらなければ `None`
/// - 後: 表の目録がタグの順の SFNT @test(letters_are_joined_and_split) @test(pairs_move_only_the_first_glyph)
fn file_of(others: &[([u8; 4], Option<&[u8]>)]) -> Option<Vec<u8>> {
    // maxp の版 0.5: グリフは 65535 個。
    const MAXP: [u8; 6] = [0, 0, 0x50, 0, 0xFF, 0xFF];
    let cmap = numbering();
    let mut tables: Vec<([u8; 4], &[u8])> = others.iter().filter_map(|(tag, table)| Some((*tag, (*table)?))).collect();
    tables.push((*b"cmap", &cmap));
    tables.push((*b"maxp", &MAXP));
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    let count = u16::try_from(tables.len()).ok()?;
    let mut made = Vec::new();
    // 版 1.0。検索を速める三つの値は読まれないので 0。
    put(&mut made, &[1, 0, count, 0, 0, 0]);
    let mut at = u32::from(count).checked_mul(16)?.checked_add(12)?;
    for (tag, table) in &tables {
        let length = u32::try_from(table.len()).ok()?;
        made.extend_from_slice(tag);
        for word in [0, at, length] {
            made.extend_from_slice(&word.to_be_bytes());
        }
        at = at.checked_add(length)?;
    }
    for (_, table) in &tables {
        made.extend_from_slice(table);
    }
    Some(made)
}

/// グリフごとの、初めの文字の位置 `starts` (減らない並び) から、グリフごとの元の文字の数。`total` は全ての文字の数。
///
/// # 契約
/// - 拒む: 位置が減るか `total` を超えれば `None`
/// - 後: 同じ位置の初めのグリフは次の位置までの数、続くグリフは 0 @test(characters_are_counted_by_cluster)
fn counts(starts: &[usize], total: usize) -> Option<Vec<usize>> {
    let mut made = Vec::with_capacity(starts.len());
    let mut end = total;
    let mut before = starts.iter().rev().skip(1);
    for start in starts.iter().rev() {
        if before.next() == Some(start) {
            made.push(0);
        } else {
            made.push(end.checked_sub(*start)?);
            end = *start;
        }
    }
    made.reverse();
    Some(made)
}

/// グリフの番号の並び `glyphs` を、私用の文字として詰めた、左から右のラテン文字の並び。
///
/// # 契約
/// - 拒む: 番号や位置が 32 ビットに収まらなければ `None`
/// - 後: グリフの順の文字 @test(letters_are_joined_and_split)
fn filled(glyphs: &[u16]) -> Option<Buffer> {
    let mut buffer = Buffer::new();
    buffer.set_direction(Direction::LeftToRight);
    buffer.set_script(Script::from_iso15924_tag(Tag::new(b"Latn")));
    buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
    buffer.set_flags(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE);
    for (at, glyph) in glyphs.iter().enumerate() {
        buffer.push(FIRST.checked_add(u32::from(*glyph))?, u32::try_from(at).ok()?);
    }
    Some(buffer)
}

/// 詰め幅を読む表。
#[derive(Clone, Copy, Debug)]
pub struct Positioning<'a> {
    /// GPOS の表。
    pub gpos: Option<&'a [u8]>,
    /// GDEF の表。
    pub gdef: Option<&'a [u8]>,
    /// 古い形の kern の表。GPOS に kern の特徴の無い書体で使う。
    pub kern: Option<&'a [u8]>,
}

/// 書体を描く大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Em {
    /// em の画素の数。
    pub pixels: u32,
    /// em の設計の単位の数 (head の unitsPerEm)。
    pub units: u16,
}

/// 設計の単位の数 `design` の、大きさ `em` での画素の数。半分は大きい方へ丸める。
///
/// # 契約
/// - 拒む: em の単位が 0 か、溢れるなら `None`
/// - 後: `design × 画素 ÷ 単位` に一番近い整数で、半分は大きい方 @test(half_a_pixel_rounds_up) @test(sake_shape::uspkern script_place_adds_the_kern_feature)
fn scaled(design: i32, em: Em) -> Option<i32> {
    let units = i64::from(em.units);
    let halves = i64::from(design).checked_mul(i64::from(em.pixels))?.checked_add(units / 2)?;
    i32::try_from(halves.checked_div_euclid(units)?).ok()
}

/// グリフの並び `glyphs` の、GPOS の kern の特徴がグリフごとの送り幅へ足す画素の数。
///
/// Windows 実機 (guest/uspkern.golden) の ScriptPlace は、設計の単位の数を大きさに合わせて丸めて進みに足し、ずれは付けない。
///
/// # 契約
/// - 拒む: harfrust が組み立てられないか、大きさに合わせられなければ `None`
/// - 後: kern を掛けた送り幅と掛けない送り幅の差を大きさに合わせた数。グリフと同じ数 @test(pairs_move_only_the_first_glyph) @test(only_listed_pairs_move) @test(sake_shape::uspkern script_place_adds_the_kern_feature)
#[must_use]
pub fn kerned(tables: Positioning<'_>, em: Em, glyphs: &[u16]) -> Option<Vec<i32>> {
    let found = kern_design(tables, glyphs)?;
    found.into_iter().map(|design| scaled(design, em)).collect()
}

/// グリフの並び `glyphs` の、詰め幅がグリフごとの送り幅へ足す設計の単位の数。
///
/// # 契約
/// - 拒む: harfrust が組み立てられなければ `None`
/// - 後: kern を掛けた送り幅と掛けない送り幅の差。グリフと同じ数 @test(only_the_first_glyph_of_a_pair_begins_one) @test(sake::guests dwkern::the_default_host_matches_windows)
#[must_use]
pub fn kern_design(tables: Positioning<'_>, glyphs: &[u16]) -> Option<Vec<i32>> {
    let held = [(*b"GDEF", tables.gdef), (*b"GPOS", tables.gpos), (*b"kern", tables.kern)];
    let font = Font::new(Blob::from(file_of(&held)?), 0)?;
    let shaper = ShaperFont::new(&font);
    let advances = |features: &[Feature]| {
        let mut buffer = filled(glyphs)?;
        harfrust::shape(&shaper, &mut buffer, ShapeOptions::new().features(features)).ok()?;
        Some(buffer.glyph_positions().iter().map(|at| at.x_advance).collect::<Vec<i32>>())
    };
    let (with, without) = (advances(&[])?, advances(&[Feature::new(Tag::new(b"kern"), 0, ..)])?);
    (with.len() == glyphs.len()).then(|| with.iter().zip(&without).map(|(on, off)| on.saturating_sub(*off)).collect())
}

/// 一つの文字ずつのグリフの並び `glyphs` を、書体の GSUB の表 `gsub` と GDEF の表 `gdef` で組み替えた並び。
///
/// 読めない表の置き換えは掛からない (harfrust は壊れた部分を飛ばす)。機械の書体のファイルは内容が決まっていて、壊れた表は来ない。
///
/// # 契約
/// - 拒む: harfrust が組み立てられなければ `None`
/// - 後: ccmp と liga の置き換えを掛けた並び。元の文字の数の和は変わらない @test(letters_are_joined_and_split) @test(sake::guests dwlines::the_default_host_matches_windows)
#[must_use]
pub fn substituted(gsub: &[u8], gdef: Option<&[u8]>, glyphs: &[u16]) -> Option<Vec<Glyph>> {
    let font = Font::new(Blob::from(file_of(&[(*b"GDEF", gdef), (*b"GSUB", Some(gsub))])?), 0)?;
    let mut buffer = filled(glyphs)?;
    let off: Vec<Feature> = UNWANTED.iter().map(|tag| Feature::new(Tag::new(tag), 0, ..)).collect();
    let shaper = ShaperFont::new(&font);
    harfrust::shape(&shaper, &mut buffer, ShapeOptions::new().features(&off)).ok()?;
    let infos = buffer.glyph_infos();
    let starts: Vec<usize> = infos.iter().map(|info| usize::try_from(info.cluster).ok()).collect::<Option<_>>()?;
    infos.iter().zip(counts(&starts, glyphs.len())?).map(|(info, points)| Some(Glyph { glyph: u16::try_from(info.glyph_id).ok()?, points })).collect()
}

#[cfg(test)]
mod tests;
