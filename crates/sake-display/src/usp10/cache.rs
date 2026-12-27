//! SCRIPT_CACHE。ゲストに渡す番地ごとに、作ったときの論理フォントと、測ったグリフの幅を覚える
//! (ScriptGetFontProperties・ScriptShape・ScriptPlace・ScriptFreeCache)。
//!
//! 答えは Windows 実機 (guest/dxfont.golden、guest/uspshape.golden) で測った。

use sake_num::{Absent, OrAbsent as _};
use sake_usp10_core::places::{Cells, block_of};
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Hdc;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::guest::Va;
use sake::win::Reply;
use sake_gdi32::text::font::Font;
use sake_gdi32::text::shaping::Smooth;
use sake_save::Save;

use super::Usp10;
use super::memory::{read_word, write_words};
use super::script::{E_INVALIDARG, S_OK, layout, tables};
use crate::usp10::cases::Usp10Case;

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(Usp10, "ScriptFreeCache", script_free_cache),
    api!(Usp10, "ScriptGetFontProperties", script_get_font_properties),
];

/// SCRIPT_FONTPROPERTIES の大きさ (cBytes の値)。
const FONT_PROPERTIES_SIZE: u32 = 16;

/// 一つの SCRIPT_CACHE。
#[derive(Clone, Debug, Save)]
pub(super) struct Cache {
    /// 作ったときのフォント。
    #[save(1)]
    font: Font,
    /// 同じ番地を持つ、手放していない SCRIPT_CACHE の数。
    #[save(2)]
    holders: u32,
    /// ScriptStringAnalyse が使って、手放されなくなったか。
    #[save(3, absent = false)]
    lasting: bool,
    /// 測ったグリフの区切り (番号の上の桁) から、測ったときの書体と字の作り方へ。
    #[save(4)]
    blocks: BTreeMap<u16, Measure>,
    /// 一度引いたグリフの、前の隙間・字の幅・後ろの隙間。
    #[save(5)]
    sides: BTreeMap<u16, [i32; 3]>,
}

/// グリフの幅を測る書体と、字の作り方。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Measure {
    /// 測る DC の選んでいた書体。
    #[save(1)]
    font: Font,
    /// 測ったときの字の作り方。
    #[save(2)]
    smooth: Smooth,
}

impl Cache {
    /// まだ何も測っていない、持ち主が `holders` の SCRIPT_CACHE。
    ///
    /// # 契約
    /// - 後: `font` の空の SCRIPT_CACHE @test(sake::guests dxfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 論理フォントはどの値でも (覚えるだけ)
    const fn new(font: Font, holders: u32) -> Cache {
        Cache { font, holders, lasting: false, blocks: BTreeMap::new(), sides: BTreeMap::new() }
    }
}

/// SCRIPT_CACHE の指す区画と、作ったときのフォント。
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    /// 番地。
    pub(super) cell: u32,
    /// 作ったときのフォント。
    pub(super) font: Font,
}

/// SCRIPT_CACHE の空いた区画の番地。
///
/// # 契約
/// - 拒む: 領域に空きが無ければ `Unsupported`
/// - 後: 使っていない最初の区画の番地 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保する途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (領域の中を数えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str) -> Result<u32, End>)]
fn free_cell(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str) -> Result<u32, End> {
    let base = tables(ctx)?;
    let (_, cells) = layout();
    Cells { base, first: cells, end: sake::guest::GRANULE }
        .addresses()
        .find(|cell| !ctx.dll().caches.contains_key(cell) && !ctx.dll().measured.contains_key(cell))
        .ok_or(unsupported(api, Usp10Case::CachesRunOut))
}

/// 区画 `cell` が、前の版の保存の形 (測ったフォントだけを覚える) なら、今の形にする。DC `dc` に選んだフォントが
/// 同じ頼みなら、そのフォントにする。
///
/// # 契約
/// - 後: `cell` は `caches` にあるか、どちらにも無い @test(sake::saves every_saved_type_keeps_its_numbers)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, u32, u32))]
fn adopt(ctx: &mut Ctx<'_, '_, Usp10>, cell: u32, dc: u32) {
    let chosen = ctx.under().shaping_font(dc);
    if let Some(row) = ctx.dll_mut().measured.remove(&cell) {
        ctx.dll_mut().caches.insert(cell, Cache::new(Font::measured_request(row), 1));
    }
    if let Some(held) = ctx.dll_mut().caches.get_mut(&cell)
        && let Some(font) = chosen
        && held.font.is_unbound_request_of(&font)
    {
        held.font = font;
    }
}

/// 論理フォント `font` の SCRIPT_CACHE の番地。無ければ、まだ誰も持たないものを作る。
///
/// # 契約
/// - 拒む: [`free_cell`] の拒むものなら `Unsupported`
/// - 後: 同じ論理フォントなら同じ番地 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保する途中で止まる
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, &Font) -> Result<u32, End>)]
fn cell_of(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, font: &Font) -> Result<u32, End> {
    if let Some(cell) = ctx.dll().caches.iter().find(|(_, held)| held.font == *font).map(|(cell, _)| *cell) {
        return Ok(cell);
    }
    let cell = free_cell(ctx, api)?;
    ctx.dll_mut().caches.insert(cell, Cache::new(*font, 0));
    Ok(cell)
}

/// 論理フォント `font` の SCRIPT_CACHE を、手放されないものにする (ScriptStringAnalyse)。
///
/// # 契約
/// - 拒む: [`cell_of`] の拒むものなら `Unsupported`
/// - 後: その番地は、持ち主が全て手放しても残る @test(sake::guests uspkeep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保する途中で止まる
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, &Font) -> Result<u32, End>)]
pub(super) fn lasting_cell(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, font: &Font) -> Result<u32, End> {
    let cell = cell_of(ctx, api, font)?;
    if let Some(held) = ctx.dll_mut().caches.get_mut(&cell) {
        held.lasting = true;
    }
    Ok(cell)
}

/// SCRIPT_CACHE の場所 `cache` の指すもの。空なら DC `dc` のフォントで作って (同じフォントのものがあれば分け合って) 書く。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない SCRIPT_CACHE、フォントの分からない DC、[`cell_of`] の拒むものなら `Unsupported`
/// - 後: 空で DC が NULL なら `None`。他は区画とそのフォント。作ってあれば DC のフォントを見ない @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を確保するか書く途中で止まる
///
/// 篩型で絞らない: 番地とハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Option<Held>, End>)]
pub(super) fn cached_font(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, dc: u32, cache: u32) -> Result<Option<Held>, End> {
    let known = read_word(ctx, api, cache)?;
    if known != 0 {
        adopt(ctx, known, dc);
        let found = ctx.dll().caches.get(&known).ok_or(unsupported(api, Usp10Case::UnknownCache))?;
        return Ok(Some(Held { cell: known, font: found.font }));
    }
    if dc == 0 {
        return Ok(None);
    }
    let font = ctx.under().shaping_font(dc).ok_or(unsupported(api, Usp10Case::UnknownFont))?;
    let cell = cell_of(ctx, api, &font)?;
    write_words(ctx, api, cache, &[cell])?;
    if let Some(held) = ctx.dll_mut().caches.get_mut(&cell) {
        held.holders = held.holders.saturating_add(1);
    }
    Ok(Some(Held { cell, font }))
}

/// DC `dc` で字の幅を測る書体と、字の作り方。
///
/// # 契約
/// - 拒む: フォントの分からない DC か、測っていない品質なら `Unsupported`
/// - 後: 今選んだ書体と今の字の作り方で、DC はフォントを使ったことを覚える @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32) -> Result<Measure, End>)]
fn measure_of(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, dc: u32) -> Result<Measure, End> {
    let unknown = || unsupported(api, Usp10Case::UnknownFont);
    let font = ctx.under().shaping_font(dc).ok_or_else(unknown)?;
    let smooth = ctx.under().shaping_smooth(dc).ok_or_else(unknown)?;
    ctx.under_mut().shaping_used(dc);
    Ok(Measure { font, smooth })
}

/// 書体 `font` の番号の範囲の外のグリフの代わりの番号。
///
/// # 契約
/// - 拒む: グリフを引けない書体なら `End`
/// - 後: U+F71B、U+200B、空白の順で、書体にある最初の文字のグリフ。どれも無ければ 0 @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, &Font) -> Result<u16, End>)]
fn invalid_glyph(ctx: &Ctx<'_, '_, Usp10>, api: &'static str, font: &Font) -> Result<u16, End> {
    for unit in [0xF71B, 0x200B, 0x20] {
        if let Some(found) = ctx.under().shaping_glyph(api, font, unit)? {
            return Ok(found);
        }
    }
    Ok(0)
}

/// SCRIPT_CACHE `cell` のグリフ `glyph` の、前の隙間・字の幅・後ろの隙間。初めてのグリフは、同じ区切りを測った書体か、
/// 無ければ DC `dc` の書体で測って覚える。
///
/// # 契約
/// - 拒む: 作っていない SCRIPT_CACHE、[`measure_of`] と gdi32 の拒むものなら `End`
/// - 後: 覚えているか測った三つの幅。覚えていない区切りで DC が NULL なら `None` @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測った後で覚えずに止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32, u16) -> Result<Option<[i32; 3]>, End>)]
pub(super) fn glyph_sides(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, dc: u32, cell: u32, glyph: u16) -> Result<Option<[i32; 3]>, End> {
    let unknown = || unsupported(api, Usp10Case::UnknownCache);
    let held = ctx.dll().caches.get(&cell).ok_or_else(unknown)?;
    if let Some(known) = held.sides.get(&glyph) {
        return Ok(Some(*known));
    }
    let font = held.font;
    let own = if glyph < ctx.under().shaping_count(api, &font)? { glyph } else { invalid_glyph(ctx, api, &font)? };
    let block = block_of(own);
    let measured = ctx.dll().caches.get(&cell).and_then(|held| held.blocks.get(&block)).copied();
    let measure = match measured {
        Some(measure) => measure,
        None if dc == 0 => return Ok(None),
        None => measure_of(ctx, api, dc)?,
    };
    let sides = ctx.under().shaping_sides(api, &measure.font, own, measure.smooth)?;
    let held = ctx.dll_mut().caches.get_mut(&cell).ok_or_else(unknown)?;
    held.blocks.insert(block, measure);
    held.sides.insert(glyph, sides);
    Ok(Some(sides))
}

/// 論理フォント `font` の SCRIPT_FONTPROPERTIES の cBytes の後の三語。
///
/// # 契約
/// - 拒む: 測っていないフォントで、アラビアの伸ばし (U+0640) を持つ書体か、グリフを引けない書体なら `Unsupported`
/// - 後: 測ったフォントならその三語、他は空白の番号、無効の番号、伸ばし無し @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 論理フォントはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Usp10>, &str, &Font) -> Result<[u32; 3], End>)]
fn properties_of(ctx: &Ctx<'_, '_, Usp10>, api: &'static str, font: &Font) -> Result<[u32; 3], End> {
    if let Some(measured) = ctx.under().script_properties(font, ctx.core().code_page) {
        return Ok(measured);
    }
    if ctx.under().shaping_glyph(api, font, 0x640)?.is_some() {
        return Err(unsupported(api, Usp10Case::UnmeasuredFont));
    }
    let blank = ctx.under().shaping_glyph(api, font, 0x20)?.absent(Absent::NotFound, 0);
    Ok([u32::from(blank), 0xFFFF_0000 | u32::from(invalid_glyph(ctx, api, font)?), 0])
}

/// ScriptGetFontProperties: 空白・既定・無効・伸ばしの文字のグリフの番号と、伸ばしの最小の幅。
///
/// # 契約
/// - 拒む: NULL か読めない SCRIPT_CACHE の場所と構造、[`cached_font`] と [`properties_of`] の拒むもの、空の SCRIPT_CACHE と NULL の DC、書けない出力先なら `Unsupported`
/// - 後: 空の SCRIPT_CACHE は DC のフォントで作って書く (作ってあれば DC を見ない)。cBytes が 16 でなければ構造に触れずに E_INVALIDARG、16 なら残りの 12 バイトを書いて S_OK。どちらも最後のエラーを 0 にする @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Hdc, Va, Va)) -> Result<Reply, End>)]
fn script_get_font_properties(ctx: &mut Ctx<'_, '_, Usp10>, (dc, cache, out): (Hdc, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptGetFontProperties";
    let size = read_word(ctx, API, out.get())?;
    let Held { font, .. } = cached_font(ctx, API, dc.0, cache.get())?.ok_or(unsupported(API, Usp10Case::MissingDcWithoutCache))?;
    let properties = properties_of(ctx, API, &font)?;
    if size != FONT_PROPERTIES_SIZE {
        return ctx.fail(WinError::SUCCESS, E_INVALIDARG);
    }
    let words = out.checked_add(4).ok_or(unsupported(API, Usp10Case::UnwritableOut))?;
    write_words(ctx, API, words.get(), &properties)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}

/// ScriptFreeCache: SCRIPT_CACHE を手放して NULL にする。
///
/// # 契約
/// - 拒む: 読めない場所、作っていない SCRIPT_CACHE、書けない場所なら `Unsupported`
/// - 後: NULL の場所は E_INVALIDARG、空の SCRIPT_CACHE は S_OK。他は場所を 0 にして、最後の持ち主が手放せば忘れて最後のエラーを 0 にする @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests uspshape::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Va,)) -> Result<Reply, End>)]
fn script_free_cache(ctx: &mut Ctx<'_, '_, Usp10>, (cache,): (Va,)) -> Result<Reply, End> {
    const API: &str = "ScriptFreeCache";
    if cache.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let known = read_word(ctx, API, cache.get())?;
    if known == 0 {
        return Ok(Reply::Return(S_OK));
    }
    adopt(ctx, known, 0);
    let held = ctx.dll_mut().caches.get_mut(&known).ok_or(unsupported(API, Usp10Case::UnknownCache))?;
    held.holders = held.holders.saturating_sub(1);
    let last = held.holders == 0 && !held.lasting;
    write_words(ctx, API, cache.get(), &[0])?;
    if last {
        ctx.dll_mut().caches.remove(&known);
        return ctx.fail(WinError::SUCCESS, S_OK);
    }
    Ok(Reply::Return(S_OK))
}
