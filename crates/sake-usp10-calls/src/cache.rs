//! SCRIPT_CACHE。ゲストに渡す番地ごとに、作ったときの論理フォントと、測ったグリフの幅を覚える
//! (ScriptGetFontProperties・ScriptShape・ScriptPlace・ScriptFreeCache)。
//!
//! 答えは Windows 実機 (guest/dxfont.golden、guest/uspshape.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::args::Hdc;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use sake_gdi32_core::logfont::Font;
use sake_gdi32_core::smooth::Smooth;
use sake_gdi32_core::fonted::smooth_of;
use sake_gdi32_core::shaping;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_gdi32_core::measured;
use sake_num::{Absent, OrAbsent as _};
use sake_usp10_core::places::{Cells, block_of};
use sake_ordered::BTreeMap;

use sake_save::Save;

use crate::memory::{read_slot, read_word, write_slot, write_words};
use crate::script::{ROOM, E_INVALIDARG, S_OK, layout, tables};

/// SCRIPT_FONTPROPERTIES の大きさ (cBytes の値)。
const FONT_PROPERTIES_SIZE: u32 = 16;

/// 一つの SCRIPT_CACHE。
#[derive(Clone, Debug, Save)]
pub(crate) struct Cache {
    /// 作ったときのフォント。
    pub(crate) font: Font,
    /// 同じ番地を持つ、手放していない SCRIPT_CACHE の数。
    holders: u32,
    /// ScriptStringAnalyse が使って、手放されなくなったか。
    lasting: bool,
    /// 測ったグリフの区切り (番号の上の桁) から、測ったときの書体と字の作り方へ。
    blocks: BTreeMap<u16, Measure>,
    /// 一度引いたグリフの、前の隙間・字の幅・後ろの隙間。
    sides: BTreeMap<u16, [i32; 3]>,
}

/// グリフの幅を測る書体と、字の作り方。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Measure {
    /// 測る DC の選んでいた書体。
    font: Font,
    /// 測ったときの字の作り方。
    smooth: Smooth,
}

impl Cache {
    /// まだ何も測っていない、持ち主のいない SCRIPT_CACHE。
    ///
    /// # 契約
    /// - 後: `font` の空の SCRIPT_CACHE @test(sake::guests dxfont::the_default_host_matches_windows)
    const fn new(font: Font) -> Cache {
        Cache { font, holders: 0, lasting: false, blocks: BTreeMap::new(), sides: BTreeMap::new() }
    }
}

/// SCRIPT_CACHE の指す区画と、作ったときのフォント。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    /// 番地。
    pub(crate) cell: u32,
    /// 作ったときのフォント。
    pub(crate) font: Font,
}

/// SCRIPT_CACHE の空いた区画の番地。
///
/// # 契約
/// - 拒む: 領域に空きが無ければ `Refused`
/// - 後: 使っていない最初の区画の番地 @test(sake::guests dxfont::the_default_host_matches_windows)
fn free_cell(view: &mut dyn Uniscribe) -> Result<u32, Halt> {
    let base = tables(view)?;
    let cells = layout().cells;
    Cells { base, first: cells, end: ROOM }
        .addresses()
        .find(|cell| !view.own().caches.contains_key(cell))
        .ok_or(refused(Usp10Case::CachesRunOut))
}

/// 論理フォント `font` の SCRIPT_CACHE の番地。無ければ、まだ誰も持たないものを作る。
///
/// # 契約
/// - 拒む: [`free_cell`] の拒むものなら `Refused`
/// - 後: 同じ論理フォントなら同じ番地 @test(sake::guests uspshape::the_default_host_matches_windows)
fn cell_of(view: &mut dyn Uniscribe, font: &Font) -> Result<u32, Halt> {
    if let Some(cell) = view.own().caches.iter().find(|(_, held)| held.font == *font).map(|(cell, _)| *cell) {
        return Ok(cell);
    }
    let cell = free_cell(view)?;
    view.own_mut().caches.insert(cell, Cache::new(*font));
    Ok(cell)
}

/// 論理フォント `font` の SCRIPT_CACHE を、手放されないものにする (ScriptStringAnalyse)。
///
/// # 契約
/// - 拒む: [`cell_of`] の拒むものなら `Refused`
/// - 後: その番地は、持ち主が全て手放しても残る @test(sake::guests uspkeep::the_default_host_matches_windows)
pub(crate) fn lasting_cell(view: &mut dyn Uniscribe, font: &Font) -> Result<u32, Halt> {
    let cell = cell_of(view, font)?;
    if let Some(held) = view.own_mut().caches.get_mut(&cell) {
        held.lasting = true;
    }
    Ok(cell)
}

/// SCRIPT_CACHE の場所 `cache` の指すもの。空なら DC `dc` のフォントで作って (同じフォントのものがあれば分け合って) 書く。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない SCRIPT_CACHE、フォントの分からない DC、[`cell_of`] の拒むものなら `Refused`
/// - 後: 空で DC が NULL なら `None`。他は区画とそのフォント。作ってあれば DC のフォントを見ない @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
pub(crate) fn cached_font(view: &mut dyn Uniscribe, dc: u32, cache: WordOut) -> Result<Option<Held>, Halt> {
    let known = read_slot(view, cache)?;
    if known != 0 {
        let found = view.own().caches.get(&known).ok_or(refused(Usp10Case::UnknownCache))?;
        return Ok(Some(Held { cell: known, font: found.font }));
    }
    if dc == 0 {
        return Ok(None);
    }
    let font = shaping::font(view.fonts(), dc).ok_or(refused(Usp10Case::UnknownFont))?;
    let cell = cell_of(view, &font)?;
    write_slot(view, cache, cell)?;
    if let Some(held) = view.own_mut().caches.get_mut(&cell) {
        held.holders = held.holders.saturating_add(1);
    }
    Ok(Some(Held { cell, font }))
}

/// DC `dc` で字の幅を測る書体と、字の作り方。
///
/// # 契約
/// - 拒む: フォントの分からない DC か、測っていない品質なら `Refused`
/// - 後: 今選んだ書体と今の字の作り方で、DC はフォントを使ったことを覚える @test(sake::guests uspshape::the_default_host_matches_windows)
fn measure_of(view: &mut dyn Uniscribe, dc: u32) -> Result<Measure, Halt> {
    let unknown = || refused(Usp10Case::UnknownFont);
    let font = shaping::font(view.fonts(), dc).ok_or_else(unknown)?;
    let smooth = smooth_of(view.fonts(), dc).ok().ok_or_else(unknown)?;
    view.used(Hdc(dc));
    Ok(Measure { font, smooth })
}

/// 書体 `font` の番号の範囲の外のグリフの代わりの番号。
///
/// # 契約
/// - 拒む: グリフを引けない書体なら `Halt`
/// - 後: U+F71B、U+200B、空白の順で、書体にある最初の文字のグリフ。どれも無ければ 0 @test(sake::guests uspshape::the_default_host_matches_windows)
fn invalid_glyph(view: &dyn Uniscribe, font: &Font) -> Result<u16, Halt> {
    for unit in [0xF71B, 0x200B, 0x20] {
        if let Some(found) = shaping::glyph(view.fonts(), font, unit)? {
            return Ok(found);
        }
    }
    Ok(0)
}

/// SCRIPT_CACHE `cell` のグリフ `glyph` の、前の隙間・字の幅・後ろの隙間。初めてのグリフは、同じ区切りを測った書体か、
/// 無ければ DC `dc` の書体で測って覚える。
///
/// # 契約
/// - 拒む: 作っていない SCRIPT_CACHE、[`measure_of`] と gdi32 の拒むものなら `Halt`
/// - 後: 覚えているか測った三つの幅。覚えていない区切りで DC が NULL なら `None` @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 測った後で覚えずに止まる
pub(crate) fn glyph_sides(view: &mut dyn Uniscribe, dc: u32, cell: u32, glyph: u16) -> Result<Option<[i32; 3]>, Halt> {
    let unknown = || refused(Usp10Case::UnknownCache);
    let held = view.own().caches.get(&cell).ok_or_else(unknown)?;
    if let Some(known) = held.sides.get(&glyph) {
        return Ok(Some(*known));
    }
    let font = held.font;
    let own = if glyph < shaping::count(view.fonts(), &font)? { glyph } else { invalid_glyph(view, &font)? };
    let block = block_of(own);
    let measured = view.own().caches.get(&cell).and_then(|held| held.blocks.get(&block)).copied();
    let measure = match measured {
        Some(measure) => measure,
        None if dc == 0 => return Ok(None),
        None => measure_of(view, dc)?,
    };
    let sides = shaping::sides(view.fonts(), &measure.font, own, measure.smooth)?;
    let held = view.own_mut().caches.get_mut(&cell).ok_or_else(unknown)?;
    held.blocks.insert(block, measure);
    held.sides.insert(glyph, sides);
    Ok(Some(sides))
}

/// 論理フォント `font` の SCRIPT_FONTPROPERTIES の cBytes の後の三語。
///
/// # 契約
/// - 拒む: 測っていないフォントで、アラビアの伸ばし (U+0640) を持つ書体か、グリフを引けない書体なら `Refused`
/// - 後: 測ったフォントならその三語、他は空白の番号、無効の番号、伸ばし無し @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
fn properties_of(view: &dyn Uniscribe, font: &Font) -> Result<[u32; 3], Halt> {
    if let Some(measured) = measured::find(font, view.code_page()).map(|row| row.properties) {
        return Ok(measured);
    }
    if shaping::glyph(view.fonts(), font, 0x640)?.is_some() {
        return Err(refused(Usp10Case::UnmeasuredFont));
    }
    let blank = shaping::glyph(view.fonts(), font, 0x20)?.absent(Absent::NotFound, 0);
    Ok([u32::from(blank), 0xFFFF_0000 | u32::from(invalid_glyph(view, font)?), 0])
}

/// ScriptGetFontProperties: 空白・既定・無効・伸ばしの文字のグリフの番号と、伸ばしの最小の幅。
///
/// # 契約
/// - 拒む: NULL か読めない SCRIPT_CACHE の場所と構造、[`cached_font`] と [`properties_of`] の拒むもの、空の SCRIPT_CACHE と NULL の DC、書けない出力先なら `Refused`
/// - 後: 空の SCRIPT_CACHE は DC のフォントで作って書く (作ってあれば DC を見ない)。cBytes が 16 でなければ構造に触れずに E_INVALIDARG、16 なら残りの 12 バイトを書いて S_OK。どちらも最後のエラーを 0 にする @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn script_get_font_properties(view: &mut dyn Uniscribe, (dc, cache, out): (Hdc, WordOut, Va)) -> Result<Answer, Halt> {
    let size = read_word(view, out.get())?;
    let Held { font, .. } = cached_font(view, dc.0, cache)?.ok_or(refused(Usp10Case::MissingDcWithoutCache))?;
    let properties = properties_of(view, &font)?;
    if size != FONT_PROPERTIES_SIZE {
        return Ok(cleared(E_INVALIDARG));
    }
    let words = out.checked_add(4).ok_or(refused(Usp10Case::UnwritableOut))?;
    write_words(view, words.get(), &properties)?;
    Ok(cleared(S_OK))
}

/// ScriptFreeCache: SCRIPT_CACHE を手放して NULL にする。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない SCRIPT_CACHE、書けない場所なら `Refused`
/// - 後: NULL の場所は E_INVALIDARG、空の SCRIPT_CACHE は S_OK。他は場所を 0 にして、最後の持ち主が手放せば忘れて最後のエラーを 0 にする @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
pub fn script_free_cache(view: &mut dyn Uniscribe, (cache,): (WordOut,)) -> Result<Answer, Halt> {
    if cache.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let known = read_slot(view, cache)?;
    if known == 0 {
        return Ok(Answer::new(S_OK));
    }
    let held = view.own_mut().caches.get_mut(&known).ok_or(refused(Usp10Case::UnknownCache))?;
    held.holders = held.holders.saturating_sub(1);
    let last = held.holders == 0 && !held.lasting;
    write_slot(view, cache, 0)?;
    if last {
        view.own_mut().caches.remove(&known);
        return Ok(cleared(S_OK));
    }
    Ok(Answer::new(S_OK))
}
