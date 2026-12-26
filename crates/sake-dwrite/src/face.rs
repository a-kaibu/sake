//! 書体の実体 (IDWriteFontFace) の、寸法と字の番号と表の方法。数の規則は [`super::measure`] が決める。

use kome::Resource;

use sake_num::{Absent, OrAbsent as _};
use sake_dwrite_core::shelf::bytes;
use super::api::{E_INVALIDARG, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::fonts::Word;
use super::held::{face_at, kind_at};
use super::measure::{Asked, Sizing, design_metrics, gdi_metrics, recommended, stretched};
use super::object::{Kind, Lent};
use super::params::params;
use super::text::{given, measured, read_items};
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, DataLength, EnumNumber, Number, Param, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 一つの字の設計の寸法 (DWRITE_GLYPH_METRICS) の大きさ。
const GLYPH_BYTES: u32 = 28;

/// 字の数が `glyphs` の実体での、グリフの番号 `glyph` の指すグリフ。
///
/// # 契約
/// - 後: 実体に在る番号はそのまま、無い番号は 0 @kani(dwrite_known_glyphs)
///
/// 篩型で絞らない: 番号はどの値でも (無ければ 0)
pub(super) fn known_glyph(glyph: u16, glyphs: u32) -> u16 {
    if u32::from(glyph) < glyphs { glyph } else { 0 }
}

/// ゲストの `at` から `count` 個のグリフの番号を読む。実体に無い番号は 0 にする。
///
/// # 契約
/// - 拒む: 数が大きすぎれば `End`
/// - 後: 番号の並び。`glyphs` 以上の番号は [`known_glyph`] の 0。読めなければ access violation の答え @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (Va, u32), u32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn read_glyphs(ctx: &mut Ctx<'_, '_, Dwrite>, (at, count): (Va, u32), glyphs: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    Ok(read_items(ctx, at, (count, 2))?.map(|bytes| {
        bytes.as_chunks().0.iter().map(|pair| known_glyph(u16::from_le_bytes(*pair), glyphs)).collect()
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let face = face_at(ctx, "IDWriteFontFace::GetType", this.0)?;
    Ok(Reply::Return(face.look.look_number(Word::Kind)))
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_index(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let face = face_at(ctx, "IDWriteFontFace::GetIndex", this.0)?;
    Ok(Reply::Return(face.look.look_number(Word::Index)))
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn is_symbol_face(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let face = face_at(ctx, "IDWriteFontFace::IsSymbolFont", this.0)?;
    Ok(Reply::Return(face.look.look_number(Word::Symbol)))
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_glyph_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let face = face_at(ctx, "IDWriteFontFace::GetGlyphCount", this.0)?;
    Ok(Reply::Return(face.look.look_number(Word::Glyphs)))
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_face_simulations(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let face = face_at(ctx, "IDWriteFontFace::GetSimulations", this.0)?;
    Ok(Reply::Return(face.look.look_number(Word::Simulations)))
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_face_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let look = face_at(ctx, "IDWriteFontFace::GetMetrics", this.0)?.look;
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(&look.row.metrics))?, Reply::Return(0)))
}

/// IDWriteFontFace::GetDesignGlyphMetrics。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無いか読めない書体のファイルなら `End`。読めない番号と書けない出力先は access violation
/// - 後: グリフごとの設計の寸法の 7 語を書いて S_OK。実体に無い番号はグリフ 0 の寸法。NULL の番号は寸法を全て 0 にして E_INVALIDARG。書体の実体の寸法の準備が初めてなら最後のエラーが 0 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va, Bool32)) -> Result<Reply, End>)]
pub(super) fn get_design_glyph_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, glyphs, count, out, _sideways): (ComObject, Va, DataLength, Va, Bool32)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetDesignGlyphMetrics";
    let look = face_at(ctx, API, this.0)?.look;
    if glyphs.get() == 0 {
        let zeros = vec![0; bytes(count.0, host_len(GLYPH_BYTES)).ok_or(End::Limit(Resource::BackingBytes))?];
        return Ok(Reply::after(ctx.write_or_raise(out, &zeros)?, Reply::Return(E_INVALIDARG)));
    }
    let glyphs = match read_glyphs(ctx, (glyphs, count.0), look.row.glyphs)? {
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_glyph_indices(ctx: &mut Ctx<'_, '_, Dwrite>, (this, points, count, out): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetGlyphIndices";
    let look = face_at(ctx, API, this.0)?.look;
    if count.0 == 0 {
        return Ok(Reply::Return(S_OK));
    }
    if points.get() == 0 {
        let zeros = vec![0; bytes(count.0, 2).ok_or(End::Limit(Resource::BackingBytes))?];
        return Ok(Reply::after(ctx.write_or_raise(out, &zeros)?, Reply::Return(E_INVALIDARG)));
    }
    let points = match read_items(ctx, points, (count.0, 4))? {
        Ok(points) => points,
        Err(reply) => return Ok(reply),
    };
    let (file, face) = needs::font_file(ctx, API, look)?;
    let mut glyphs = Vec::new();
    for point in points.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)) {
        glyphs.push(file.glyph(face, point).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?);
    }
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(&glyphs))?, Reply::Return(S_OK)))
}

/// 渡した表 `tables` の中の、名前が `tag` の表。
///
/// # 契約
/// - 拒む: まだ渡していなければ `None`
/// - 後: 名前の同じ表 @kani(dwrite_lent_tables)
///
/// 篩型で絞らない: 名前はどの値でも (比べるだけ)
pub(super) fn lent_table(tables: &[Lent], tag: u32) -> Option<Lent> {
    tables.iter().find(|known| known.tag == tag).copied()
}

/// 書体の実体 `this` の表 `tag` の、ゲストのメモリの区画。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無い書体のファイルか、メモリが尽きれば `End`
/// - 後: 書体に無い表なら `None`。初めて渡す表なら中身を写した新しい区画、二度目からは同じ区画 @test(sake::guests dwedge::the_default_host_matches_windows) @test(sake::guests dwface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, u32) -> Result<Option<Lent>, End>)]
fn shared_table(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, tag: u32) -> Result<Option<Lent>, End> {
    let Kind::FontFace { face, tables } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    if let Some(known) = lent_table(tables, tag) {
        return Ok(Some(known));
    }
    let (file, index) = needs::font_file(ctx, api, face.look)?;
    let Some(bytes) = file.table(index, tag.to_le_bytes()).map(<[u8]>::to_vec) else { return Ok(None) };
    let size = measured(bytes.len())?;
    let base = ctx.surface_memory(size)?;
    if ctx.write_or_raise(base, &bytes)?.is_err() {
        return Err(state("書体の表の区画"));
    }
    let table = Lent { tag, base: base.get(), size };
    let Some(Kind::FontFace { tables, .. }) = ctx.dll_mut().objects.kind_mut(this) else { return Err(unsupported(api, DwriteCase::NotObject)) };
    tables.push(table);
    Ok(Some(table))
}

/// IDWriteFontFace::TryGetFontTable。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタか、機械に無い書体のファイルか、メモリが尽きれば `End`。書けない出力先なら access violation
/// - 後: 表が在れば、中身の区画と大きさと、NULL の印、1 を書く。同じ表は何度取っても同じ区画。無ければ NULL・0・NULL・0 を書く。答えはどちらも S_OK。書体の表の準備が初めてなら最後のエラーが 0 @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwfirsttable::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Number, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn try_get_font_table(ctx: &mut Ctx<'_, '_, Dwrite>, (this, tag, data, size, context, exists): (ComObject, Number, Va, Va, Va, Va)) -> Result<Reply, End> {
    let table = shared_table(ctx, "IDWriteFontFace::TryGetFontTable", this.0, tag.0)?;
    works(ctx, Work::Table)?;
    let words = table.map(|table| [table.base, table.size, 0, 1]).absent(Absent::Omitted, [0; 4]);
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
/// - 拒む: 書体の実体でないポインタなら `End`
/// - 後: 何もしない。表の区画は実体が在る間は残る @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Param)) -> Result<Reply, End>)]
pub(super) fn release_font_table(ctx: &mut Ctx<'_, '_, Dwrite>, (this, _context): (ComObject, Param)) -> Result<Reply, End> {
    face_at(ctx, "IDWriteFontFace::ReleaseFontTable", this.0)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, EnumNumber, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_recommended_rendering_mode(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, ratio, measuring, settings, out): (ComObject, SingleBits, SingleBits, EnumNumber, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetRecommendedRenderingMode";
    let look = face_at(ctx, API, this.0)?.look;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if settings.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let chosen = params(ctx, API, settings.0)?.old_mode();
    let (file, face) = needs::font_file(ctx, API, look)?;
    match recommended(Asked { chosen, measuring: measuring.0 }, Sizing { em: em.0, ratio: ratio.0 }, file.table(face, *b"gasp").absent_default(Absent::NotFound)) {
        Some(mode) => given(ctx, out, &[mode]),
        None => Ok(Reply::Return(E_INVALIDARG)),
    }
}

/// IDWriteFontFace::GetGdiCompatibleMetrics。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`。読めない行列と書けない出力先は access violation
/// - 後: 画素に合わせた寸法 ([`gdi_metrics`]) の 10 語を書いて S_OK。大きさか比が 0 より大きくないか、行列が NaN を含めば全て 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_gdi_compatible_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, em, ratio, transform, out): (ComObject, SingleBits, SingleBits, Va, Va)) -> Result<Reply, End> {
    let look = face_at(ctx, "IDWriteFontFace::GetGdiCompatibleMetrics", this.0)?.look;
    let stretch = if transform.get() == 0 {
        Some(1.0)
    } else {
        match ctx.read_or_raise::<[u32; 6]>(transform)? {
            Ok(matrix) => stretched(matrix),
            Err(reply) => return Ok(reply),
        }
    };
    let metrics = stretch.and_then(|stretch| gdi_metrics(look.row.metrics, Sizing { em: em.0, ratio: ratio.0 }, stretch));
    let result = if metrics.is_some() { S_OK } else { E_INVALIDARG };
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(&metrics.absent_default(Absent::Omitted)))?, Reply::Return(result)))
}
