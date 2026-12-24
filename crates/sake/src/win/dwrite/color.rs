//! 色の字の分け方 (IDWriteFactory2・IDWriteFactory4 の TranslateColorGlyphRun)。
//!
//! 色の表を持たない書体の字の並びは、どの引数でも DWRITE_E_NOCOLOR を答える (Windows 実機 guest/dwfall.golden の color)。

use super::Dwrite;
use super::cases::DwriteCase;
use super::factory::begun;
use super::held::face_at;
use super::needs;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::{ComObject, EnumNumber, Flags, Index, SingleBits};
use crate::win::ctx::Ctx;

/// DWRITE_E_NOCOLOR: 色の字が無い。
const E_NOCOLOR: u32 = 0x8898_500C;

/// 書体の色の表の名前。どれも無い書体に色の字は無い。
const COLOR_TABLES: [[u8; 4]; 4] = [*b"COLR", *b"SVG ", *b"CBDT", *b"sbix"];

/// 工場 `factory` の、字の並び `run` (DWRITE_GLYPH_RUN) を色の層へ分けた並びを `out` へ書く。
///
/// # 契約
/// - 拒む: 工場でないポインタか、並びの書体が実体でないか、機械に無いファイルか、色の表を持つ書体なら `End`。書けない出力先と読めない並びは access violation
/// - 後: 出力先を NULL にして DWRITE_E_NOCOLOR。最後のエラーは変えない @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を NULL にした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Va, Va) -> Result<Reply, End>)]
fn layered(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, run: Va, out: Va) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, factory, out)? {
        return Ok(reply);
    }
    let face = match ctx.read_or_raise::<u32>(run)? {
        Ok(face) => face,
        Err(reply) => return Ok(reply),
    };
    let look = face_at(ctx, api, face)?.look;
    let (file, index) = needs::font_file(ctx, api, look)?;
    uncolored(COLOR_TABLES.map(|tag| file.table(index, tag).is_some())).map(Reply::Return).ok_or(unsupported(api, DwriteCase::ColorFont))
}

/// 色の表 ([`COLOR_TABLES`]) のそれぞれを持つか `held` の書体の答え。
///
/// # 契約
/// - 拒む: 色の表を一つでも持てば `None`
/// - 後: 一つも無ければ DWRITE_E_NOCOLOR @kani(dwrite_color_tables)
pub(super) const fn uncolored(held: [bool; 4]) -> Option<u32> {
    match held {
        [false, false, false, false] => Some(E_NOCOLOR),
        _ => None,
    }
}

/// IDWriteFactory2::TranslateColorGlyphRun。
///
/// # 契約
/// - 拒む: [`layered`] の拒むもの
/// - 後: 色の表の無い書体なら [`layered`] の答え。原点・説明・測り方・変換・色の組は答えを変えない @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`layered`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, Va, Va, EnumNumber, Va, Index, Va)) -> Result<Reply, End>)]
pub(super) fn translate_color_glyph_run(ctx: &mut Ctx<'_, '_, Dwrite>, (this, _, _, run, _, _, _, _, out): (ComObject, SingleBits, SingleBits, Va, Va, EnumNumber, Va, Index, Va)) -> Result<Reply, End> {
    layered(ctx, "IDWriteFactory::TranslateColorGlyphRun", this.0, run, out)
}

/// IDWriteFactory4::TranslateColorGlyphRun。
///
/// # 契約
/// - 拒む: [`layered`] の拒むもの
/// - 後: 色の表の無い書体なら [`layered`] の答え。求める形も答えを変えない @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`layered`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, Va, Va, Flags, EnumNumber, Va, Index, Va)) -> Result<Reply, End>)]
pub(super) fn translate_color_glyph_run_4(ctx: &mut Ctx<'_, '_, Dwrite>, (this, _, _, run, _, _, _, _, _, out): (ComObject, SingleBits, SingleBits, Va, Va, Flags, EnumNumber, Va, Index, Va)) -> Result<Reply, End> {
    layered(ctx, "IDWriteFactory4::TranslateColorGlyphRun", this.0, run, out)
}
