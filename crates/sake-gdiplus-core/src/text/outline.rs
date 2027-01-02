//! `GdipAddPathString`: 文章の字の輪郭を道へ足す。

use sake_font::sysface::{Face, FontFile};
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::format::{Format, Generic};
use sake_gdiplus_rules::path::{Node, Path};
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::text::outline::{BOTTOM, Corner, Room, Spread, Stand, UNITS, glyph, kerns, padding, plain};
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, EnumNumber, GpFamily, GpFormat, GpPath};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::order::{face_in, read_text, refused};
use crate::cases::GdiplusCase;
use crate::font::family::Family;
use crate::font::tables::use_cells;
use crate::objects::{answer, held, held_mut};

#[cfg(test)]
mod tests;

/// OS/2 の fsSelection の、斜体と太字のビット。
const SLANTED_OR_BOLD: u16 = 0x21;
/// 改行の字。
const NEW_LINE: u16 = 0x0a;
/// `FontStyleRegular`。
const REGULAR: u32 = 0;

/// `GdipAddPathString` の借りる状態。
pub struct State<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 道の表。
    pub paths: &'a mut BTreeMap<u32, Path>,
    /// 並べ方の表。
    pub formats: &'a BTreeMap<u32, Format>,
    /// 族の表。
    pub families: &'a mut BTreeMap<u32, Family>,
    /// 輪郭を道にしたことのある機械の族の名前。
    pub outlined: &'a mut Vec<Vec<u16>>,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
}

/// 並べる書体と大きさ。
struct Type<'a> {
    file: &'a FontFile,
    face: &'a Face,
    index: usize,
    em: u16,
    ascent: u16,
    line: u16,
}

/// 族 `handle` の標準の面。機械の族は、英語の名前が同じで斜体でも太字でもない、ただ一つの面。
fn regular<'a>(families: &'a BTreeMap<u32, Family>, files: &'a [FontFile], handle: u32) -> Result<(&'a FontFile, &'a Face), Halt> {
    let Some(Family::Machine(listed)) = families.get(&handle) else { return face_in(families, files, handle) };
    let mut found = None;
    for file in files {
        for face in &file.faces {
            let named = listed.names.first().is_some_and(|name| face.english == name.units);
            if named && face.outline.selection & SLANTED_OR_BOLD == 0 && found.replace((file, face)).is_some() {
                return Err(refused(GdiplusCase::UnloadedFace));
            }
        }
    }
    found.ok_or_else(|| refused(GdiplusCase::UnloadedFace))
}

/// 道にする文章の並べ方。
#[derive(Clone, Copy)]
struct Set {
    typographic: bool,
    align: u32,
    line_align: u32,
}

/// 並べ方を読む。測った並べ方 (NULL・既定・活字と、それらの揃えを替えたもの) の他は断る。
fn arranged(formats: &BTreeMap<u32, Format>, format: GpFormat) -> Result<Result<Set, Status>, Halt> {
    if format.0 == 0 {
        return Ok(Ok(Set { typographic: false, align: 0, line_align: 0 }));
    }
    let found = match held(formats, format.0)? {
        Ok(found) => found,
        Err(status) => return Ok(Err(status)),
    };
    let plain = Format { align: 0, line_align: 0, ..found.clone() };
    let typographic = plain == Format::shared(Generic::Typographic);
    if typographic || plain == Format::new(0) || plain == Format::shared(Generic::Default) {
        return Ok(Ok(Set { typographic, align: found.align, line_align: found.line_align }));
    }
    Err(refused(GdiplusCase::UnmeasuredPathText))
}

impl Type<'_> {
    /// 一行 `units` の字のグリフの番号と送り幅。
    fn glyphs(&self, units: &[u16]) -> Result<Vec<(u16, u16)>, Halt> {
        let tables = self.file.kerning(self.face).ok_or(refused(GdiplusCase::UndrawableLetter))?;
        if units.len() > 1 && (tables.pairs || tables.gpos.is_some_and(kerns)) {
            return Err(refused(GdiplusCase::UnmeasuredPathText));
        }
        let mut found = Vec::new();
        for &unit in units {
            if !plain(unit) {
                return Err(refused(GdiplusCase::UnmeasuredPathText));
            }
            let index = self.file.glyph(self.index, u32::from(unit)).ok_or(refused(GdiplusCase::UndrawableLetter))?;
            if index == 0 {
                return Err(refused(GdiplusCase::UnmeasuredPathText));
            }
            let extent = self.file.extent(self.index, index).ok_or(refused(GdiplusCase::UndrawableLetter))?;
            found.push((index, extent.width));
        }
        Ok(found)
    }

    /// グリフ `index` の輪郭 (em の単位)。
    fn contours(&self, index: u16) -> Result<Vec<Vec<Corner>>, Halt> {
        let contours = self.file.design_contours(self.index, index).ok_or(refused(GdiplusCase::UndrawableLetter))?;
        Ok(contours.into_iter().map(|contour| contour.into_iter().map(|point| Corner { at: Point { x: Real::from_int(i32::from(point.x)), y: Real::from_int(i32::from(point.y)) }, on: point.on }).collect()).collect())
    }
}

/// 呼び元の長方形 `rect` (左上と幅と高さ) に文章 `units` を並べた道の点。長方形に入り切らない折り返しと切り落としは測っていない。
fn laid(kind: &Type<'_>, units: &[u16], [x, y, width, height]: [Real; 4], size: Real, set: Set) -> Result<Vec<Node>, Halt> {
    let scale = size / Real::from_int(i32::from(kind.em));
    let em = Real::from_int(i32::from(kind.em));
    let pad = if set.typographic { Real::ZERO } else { padding(kind.em) };
    let mut lines = Vec::new();
    for line in units.split(|&unit| unit == NEW_LINE) {
        lines.push(kind.glyphs(line)?);
    }
    let spread = Spread { em: kind.em, typographic: set.typographic };
    let count = Real::from_int(i32::try_from(lines.len()).map_err(|_| refused(GdiplusCase::OversizedText))?);
    let bottom = if set.typographic { Real::ZERO } else { BOTTOM };
    let tall = count * Real::from_int(i32::from(kind.line)) * UNITS / em + bottom;
    let down = Room::of(height, size, tall).shift(set.line_align) * em / UNITS;
    let ascent = Real::from_int(i32::from(kind.ascent));
    let per = em / size;
    let mut base = ascent + down;
    let mut nodes = Vec::new();
    for line in lines {
        let along = line.iter().fold(Real::ZERO, |total, &(_, across)| total + spread.advance(across));
        let used = (along + pad + pad) * UNITS / em;
        // 右の余白の他に em の 1/8 の余りが無い幅は、折り返すかを測っていない。
        if !width.is_zero() && width.below((used + BOTTOM) / UNITS * size) {
            return Err(refused(GdiplusCase::UnmeasuredPathText));
        }
        let mut pen = pad + Room::of(width, size, used).shift(set.align) * em / UNITS;
        for (index, across) in line {
            let stand = Stand { origin: Point { x, y }, pen: Point { x: pen, y: base }, scale, per };
            nodes.extend(glyph(&kind.contours(index)?, stand).ok_or(refused(GdiplusCase::UnmeasuredPathText))?);
            pen = pen + spread.advance(across);
        }
        base = base + Real::from_int(i32::from(kind.line));
    }
    if !height.is_zero() && height.below(tall / UNITS * size) {
        return Err(refused(GdiplusCase::UnmeasuredPathText));
    }
    Ok(nodes)
}

/// 機械の族 `handle` の輪郭を初めて道にするか (Windows は書体を読んで、最後のエラーを 0 にする)。
fn first_use(families: &BTreeMap<u32, Family>, outlined: &mut Vec<Vec<u16>>, handle: u32) -> bool {
    let Some(Family::Machine(listed)) = families.get(&handle) else { return false };
    let Some(name) = listed.names.first() else { return false };
    let fresh = !outlined.iter().any(|known| known == name.units);
    if fresh {
        outlined.push(name.units.to_vec());
    }
    fresh
}

/// `GdipAddPathString(道, 文章, 長さ, 族, 書式, 大きさ, 長方形, 並べ方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、面の無い族は `UnloadedFace`、測っていない文章・書式・並べ方・長方形は `UnmeasuredPathText`
/// - 後: 道・文章・族・長方形のどれかが NULL なら InvalidParameter。他は字の輪郭を足して Ok @test(sake::guests gdipaps::the_default_host_matches_windows)
pub fn add_path_string(mut state: State<'_>, (path, text, length, family, style, size, rect, format): (GpPath, Va, DataLength, GpFamily, EnumNumber, Real, Va, GpFormat)) -> Result<Answer, Halt> {
    if path.0 == 0 || text.get() == 0 || family.0 == 0 || rect.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let set = match arranged(state.formats, format)? {
        Ok(set) => set,
        Err(status) => return Ok(answer(status)),
    };
    let (cells, error) = match use_cells(state.families, family.0)? {
        Ok(used) => used,
        Err(status) => return Ok(answer(status)),
    };
    let units = read_text(&mut state.guest, text, length.0.cast_signed())?;
    let rect = state.guest.words::<4>(rect)?.map(Real::from_bits);
    if style.0 != REGULAR || !size.is_finite() || size.at_most(Real::ZERO) {
        return Err(refused(GdiplusCase::UnmeasuredPathText));
    }
    let (file, face) = regular(state.families, state.files, family.0)?;
    let index = file.faces.iter().position(|one| std::ptr::eq(one, face)).ok_or(refused(GdiplusCase::UnloadedFace))?;
    let kind = Type { file, face, index, em: cells.em, ascent: cells.ascent, line: cells.line };
    let nodes = laid(&kind, &units, rect, size, set)?;
    let found = match held_mut(state.paths, path.0)? {
        Ok(found) => found,
        Err(status) => return Ok(answer(status)),
    };
    if !nodes.is_empty() {
        found.nodes.extend(nodes);
        found.fresh = false;
    }
    let mut told = answer(Status::Ok);
    told.error = error.or_else(|| first_use(state.families, state.outlined, family.0).then_some(WinError::SUCCESS));
    Ok(told)
}
