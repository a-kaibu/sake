//! 書体の実体 (IDWriteFontFace) の、寸法と字の番号と表の方法。数の規則は [`super::measure`] が決める。

use kome::Resource;

use super::api::{E_INVALIDARG, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::held::face_of;
use super::measure::{design_metrics, gdi_metrics, recommended};
use super::params::params;
use super::text::{given, measured, read_items};
use super::{Dwrite, needs};
use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;

/// ゲストの `at` から `count` 個のグリフの番号を読む。実体に無い番号は 0 にする。
///
/// # 契約
/// - 拒む: 数が大きすぎれば `End`
/// - 後: 番号の並び。`glyphs` 以上の番号は 0。読めなければ access violation の答え @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (Va, u32), u32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn read_glyphs(ctx: &mut Ctx<'_, '_, Dwrite>, (at, count): (Va, u32), glyphs: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    Ok(read_items(ctx, at, (count, 2))?.map(|bytes| {
        bytes.chunks_exact(2).filter_map(|pair| pair.try_into().ok().map(u16::from_le_bytes)).map(|glyph| if u32::from(glyph) < glyphs { glyph } else { 0 }).collect()
    }))
}

/// IDWriteFontFace::GetType。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: 実体の種類 (DWRITE_FONT_FACE_TYPE) @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let face = face_of(ctx, "IDWriteFontFace::GetType", this)?;
    Ok(Reply::Return(face.look.row.kind))
}

/// IDWriteFontFace::GetIndex。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: ファイルの中の実体の番号 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_index(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let face = face_of(ctx, "IDWriteFontFace::GetIndex", this)?;
    Ok(Reply::Return(face.look.row.index))
}

/// IDWriteFontFace::IsSymbolFont。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: 記号の書体なら 1 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn is_symbol_face(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let face = face_of(ctx, "IDWriteFontFace::IsSymbolFont", this)?;
    Ok(Reply::Return(face.look.row.symbol))
}

/// IDWriteFontFace::GetGlyphCount。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: 字の数 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_glyph_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let face = face_of(ctx, "IDWriteFontFace::GetGlyphCount", this)?;
    Ok(Reply::Return(face.look.row.glyphs))
}

/// IDWriteFontFace::GetSimulations。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: 表の模倣と足した模倣 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_face_simulations(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let face = face_of(ctx, "IDWriteFontFace::GetSimulations", this)?;
    Ok(Reply::Return(face.look.simulations()))
}

/// IDWriteFontFace::GetMetrics。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 設計の寸法の 10 語を書く。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_face_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (u32, Va)) -> Result<Reply, End> {
    let look = face_of(ctx, "IDWriteFontFace::GetMetrics", this)?.look;
    Ok(ctx.write_or_raise(out, &le_bytes(&look.row.metrics))?.err().unwrap_or(Reply::Return(0)))
}

/// IDWriteFontFace::GetDesignGlyphMetrics。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルなら `End`。読めない番号と書けない出力先は access violation
/// - 後: グリフごとの設計の寸法の 7 語を書いて S_OK。実体に無い番号はグリフ 0 の寸法。NULL の番号か、数が 0 の呼び出しは E_INVALIDARG。書体の実体の寸法の準備が初めてなら最後のエラーが 0 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_design_glyph_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, glyphs, count, out, _sideways): (u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetDesignGlyphMetrics";
    let look = face_of(ctx, API, this)?.look;
    if glyphs.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let glyphs = match read_glyphs(ctx, (glyphs, count), look.row.glyphs)? {
        Ok(glyphs) => glyphs,
        Err(reply) => return Ok(reply),
    };
    let (file, face) = needs::font_file(ctx, API, look)?;
    let mut words = Vec::new();
    for glyph in glyphs {
        words.extend(design_metrics(file.extent(face, glyph).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?).map(i32::cast_unsigned));
    }
    works(ctx, Work::Design)?;
    given(ctx, out, &words)
}

/// IDWriteFontFace::GetGlyphIndices。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルなら `End`。読めない文字と書けない出力先は access violation
/// - 後: 文字ごとのグリフの番号 (無い文字は 0) を書いて S_OK。文字が NULL で数が 0 でなければ、番号に 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_glyph_indices(ctx: &mut Ctx<'_, '_, Dwrite>, (this, points, count, out): (u32, Va, u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetGlyphIndices";
    let look = face_of(ctx, API, this)?.look;
    if count == 0 {
        return Ok(Reply::Return(S_OK));
    }
    if points.get() == 0 {
        let zeros = vec![0; host_len(count.checked_mul(2).ok_or(End::Limit(Resource::BackingBytes))?)];
        return Ok(ctx.write_or_raise(out, &zeros)?.err().unwrap_or(Reply::Return(E_INVALIDARG)));
    }
    let points = match read_items(ctx, points, (count, 4))? {
        Ok(points) => points,
        Err(reply) => return Ok(reply),
    };
    let (file, face) = needs::font_file(ctx, API, look)?;
    let mut glyphs = Vec::new();
    for point in points.chunks_exact(4).filter_map(|word| word.try_into().ok().map(u32::from_le_bytes)) {
        glyphs.push(file.glyph(face, point).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?);
    }
    Ok(ctx.write_or_raise(out, &le_bytes(&glyphs))?.err().unwrap_or(Reply::Return(S_OK)))
}

/// IDWriteFontFace::TryGetFontTable。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無い書体のファイルか、メモリが尽きれば `End`。書けない出力先なら access violation
/// - 後: 表が在れば、中身を置いた新しい区画と大きさと、放すための印、1 を書く。無ければ NULL・0・NULL・0 を書く。答えはどちらも S_OK。書体の表の準備が初めてなら最後のエラーが 0 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn try_get_font_table(ctx: &mut Ctx<'_, '_, Dwrite>, (this, tag, data, size, context, exists): (u32, u32, Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::TryGetFontTable";
    let look = face_of(ctx, API, this)?.look;
    let (file, face) = needs::font_file(ctx, API, look)?;
    let table = file.table(face, tag.to_le_bytes()).map(<[u8]>::to_vec);
    works(ctx, Work::Table)?;
    let words = if let Some(table) = table {
        let length = measured(table.len())?;
        let base = ctx.surface_memory(length)?;
        if ctx.write_or_raise(base, &table)?.is_err() {
            return Err(crate::win::state("書体の表の区画"));
        }
        [base.get(), length, base.get(), 1]
    } else {
        [0; 4]
    };
    for (out, word) in [data, size, context, exists].into_iter().zip(words) {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteFontFace::ReleaseFontTable。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、表の印でない `context` なら `End`
/// - 後: TryGetFontTable の区画を空ける。NULL の印は何もしない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn release_font_table(ctx: &mut Ctx<'_, '_, Dwrite>, (this, context): (u32, Va)) -> Result<Reply, End> {
    face_of(ctx, "IDWriteFontFace::ReleaseFontTable", this)?;
    if context.get() != 0 {
        ctx.free_surface_memory(context)?;
    }
    Ok(Reply::Return(0))
}

/// IDWriteFontFace::GetRecommendedRenderingMode。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、描画の設定でない `settings` か、機械に無い書体のファイルなら `End`。書けない出力先なら access violation
/// - 後: 勧める方法 ([`recommended`]) を書いて S_OK。知らない測り方と NULL の設定は 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwmode::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, u32, u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_recommended_rendering_mode(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, ratio, measuring, settings, out): (u32, u32, u32, u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetRecommendedRenderingMode";
    let look = face_of(ctx, API, this)?.look;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if settings == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let chosen = params(ctx, API, settings)?.old_mode();
    let (file, face) = needs::font_file(ctx, API, look)?;
    match recommended(chosen, (em, ratio), measuring, file.table(face, *b"gasp").unwrap_or_default()) {
        Some(mode) => given(ctx, out, &[mode]),
        None => Ok(Reply::Return(E_INVALIDARG)),
    }
}

/// IDWriteFontFace::GetGdiCompatibleMetrics。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、行列を渡せば `End`。書けない出力先なら access violation
/// - 後: 画素に合わせた寸法 ([`gdi_metrics`]) の 10 語を書いて S_OK。大きさか比が 0 より大きくなければ全て 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_gdi_compatible_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, ratio, transform, out): (u32, u32, u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetGdiCompatibleMetrics";
    let look = face_of(ctx, API, this)?.look;
    if transform != 0 {
        return Err(unsupported(API, DwriteCase::Transform));
    }
    let metrics = gdi_metrics(look.row.metrics, em, ratio);
    let result = if metrics.is_some() { S_OK } else { E_INVALIDARG };
    Ok(ctx.write_or_raise(out, &le_bytes(&metrics.unwrap_or_default()))?.err().unwrap_or(Reply::Return(result)))
}
