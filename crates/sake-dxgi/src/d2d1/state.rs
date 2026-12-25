//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use sake_save::Save;
use super::D2d1;
use super::factory::{DPI, answer, raw};
use super::form::{self, LARGEST};
use super::object::{Body, given, made, stranger};
use super::target::{Place, Target, change, target};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Offset};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

#[cfg(kani)]
mod proofs;

/// 最後の滑らかさ (D2D1_ANTIALIAS_MODE_ALIASED)。
pub(super) const LAST_SMOOTHING: u32 = 1;
/// 最後の文字の滑らかさ (D2D1_TEXT_ANTIALIAS_MODE_ALIASED)。
const LAST_TEXT: u32 = 3;

/// 描画の状態 (D2D1_DRAWING_STATE_DESCRIPTION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct State {
    /// 滑らかさ (D2D1_ANTIALIAS_MODE)。
    #[save(1)]
    pub(super) smoothing: u32,
    /// 文字の滑らかさ (D2D1_TEXT_ANTIALIAS_MODE)。
    #[save(2)]
    pub(super) text: u32,
    /// 印 (二つの D2D1_TAG)。
    #[save(3)]
    pub(super) tags: [u32; 4],
    /// 変換。
    #[save(4)]
    pub(super) matrix: [u32; 6],
}

impl State {
    /// 記述の 12 語 `words` の状態。
    ///
    /// # 契約
    /// - 後: [`State::words`] の逆 @kani(d2d_states_round_trip) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    pub(super) const fn new([smoothing, text, a, b, c, d, xx, xy, yx, yy, x, y]: [u32; 12]) -> State {
        State { smoothing, text, tags: [a, b, c, d], matrix: [xx, xy, yx, yy, x, y] }
    }

    /// 記述の 12 語。
    ///
    /// # 契約
    /// - 後: 滑らかさ、文字の滑らかさ、印、変換の順 @kani(d2d_states_round_trip) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    pub(super) const fn words(&self) -> [u32; 12] {
        let ([a, b, c, d], [xx, xy, yx, yy, x, y]) = (self.tags, self.matrix);
        [self.smoothing, self.text, a, b, c, d, xx, xy, yx, yy, x, y]
    }

    /// `asked` を写した後の状態。知らない滑らかさは、滑らかさを変える方法と同じく元のまま残る。
    ///
    /// # 契約
    /// - 後: 滑らかさと文字の滑らかさは、知る値なら `asked` のもの、知らない値なら元のもの。印と変換は `asked` のもの @kani(d2d_states_keep_known_modes) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    pub(super) const fn restored(&self, asked: State) -> State {
        State {
            smoothing: if asked.smoothing > LAST_SMOOTHING { self.smoothing } else { asked.smoothing },
            text: if asked.text > LAST_TEXT { self.text } else { asked.text },
            ..asked
        }
    }
}

/// 構造体を返す方法の答え: 番地 `out` へ語の並び `values` を書き、書いた番地を返す。
///
/// # 契約
/// - 拒む: NULL の番地は `NullPointer`
/// - 後: 書ければ `out`、触れられなければ access violation @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, &[u32]) -> Result<Reply, End>)]
pub(super) fn structure(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, values: &[u32]) -> Result<Reply, End> {
    given(api, &[out])?;
    Ok(ctx.write_or_raise(out, &le_bytes(values))?.err().unwrap_or(Reply::Return(out.get())))
}

/// 種類 `kind`、形式 `code`・`alpha` の描画先を頼む記述が、描画先 `held` の種類と形式に合うか。
///
/// # 契約
/// - 後: 種類が 0 か同じで、形式と透けが 0 か同じなら `true`。種類を頼まずに作った描画先は D2D1_RENDER_TARGET_TYPE_HARDWARE @kani(d2d_supported_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn supports((held, format): (u32, form::Format), [kind, code, alpha]: [u32; 3]) -> bool {
    let held = if held == 0 { HARDWARE } else { held };
    (kind == 0 || kind == held) && (code == 0 || code == format.code) && (alpha == 0 || alpha == format.alpha)
}

/// D2D1_RENDER_TARGET_TYPE_HARDWARE。
const HARDWARE: u32 = 2;

/// 番地 `from` の `N` 語を読み、描画先 `this` の状態を `change` で変える。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`、NULL の番地は `NullPointer`
/// - 後: 読めれば `set` の変えた状態を持ち、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Va), F) -> Result<Reply, End>)]
fn set_words<F: FnOnce(&mut Target, [u32; N]), const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, from): (u32, Va), set: F) -> Result<Reply, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    target(ctx.dll(), api, this)?;
    given(api, &[from])?;
    match ctx.read_or_raise::<[u32; N]>(from)? {
        Ok(words) => {
            set(change(ctx, api, this)?, words);
            Ok(Reply::Return(0))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::SetTransform。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 行列をそのまま持つ (NaN や無限大も) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, matrix): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTransform";
    set_words(ctx, API, (this.0, matrix), |target, matrix| target.state.matrix = matrix)
}

/// ID2D1RenderTarget::GetTransform。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 6 個の数を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTransform";
    let matrix = target(ctx.dll(), API, this.0)?.state.matrix;
    answer(ctx, API, out, &matrix)
}

/// ID2D1RenderTarget::SetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 0 か 1 なら滑らかさを変え、他は変えない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetAntialiasMode";
    let target = change(ctx, API, this.0)?;
    if mode.0 <= LAST_SMOOTHING {
        target.state.smoothing = mode.0;
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 滑らかさ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.smoothing))
}

/// ID2D1RenderTarget::SetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 0 から 3 なら文字の滑らかさを変え、他は変えない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTextAntialiasMode";
    let target = change(ctx, API, this.0)?;
    if mode.0 <= LAST_TEXT {
        target.state.text = mode.0;
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 文字の滑らかさ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.text))
}

/// ID2D1RenderTarget::GetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 文字の描き方を持たないので NULL を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextRenderingParams";
    target(ctx.dll(), API, this.0)?;
    answer(ctx, API, out, &[0])
}

/// ID2D1RenderTarget::SetTags。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 二つの 64 ビットの印を持つ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End>)]
pub(super) fn set_tags(ctx: &mut Ctx<'_, '_, D2d1>, (this, a, b, c, d): (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTags";
    change(ctx, API, this.0)?.state.tags = [a.0, b.0, c.0, d.0];
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetTags。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: NULL でない出力先に、二つの印をそれぞれ書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_tags(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTags";
    let tags = target(ctx.dll(), API, this.0)?.state.tags;
    Ok(write_tags(ctx, [first, second], tags)?.unwrap_or(Reply::Return(0)))
}

/// ID2D1RenderTarget::SaveDrawingState。
///
/// # 契約
/// - 拒む: 描画先か描画の状態のポインタでなければ `End`
/// - 後: 描画先の状態を描画の状態へ写す @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn save_drawing_state(ctx: &mut Ctx<'_, '_, D2d1>, (this, block): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SaveDrawingState";
    let words = target(ctx.dll(), API, this.0)?.state.words();
    super::style::hold_state(ctx, API, block.0, words)
}

/// ID2D1RenderTarget::RestoreDrawingState。
///
/// # 契約
/// - 拒む: 描画先か描画の状態のポインタでなければ `End`
/// - 後: 描画の状態を [`State::restored`] で描画先へ写す @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn restore_drawing_state(ctx: &mut Ctx<'_, '_, D2d1>, (this, block): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::RestoreDrawingState";
    target(ctx.dll(), API, this.0)?;
    let (_, Body::Block(words)) = made(ctx.dll(), API, block.0)? else { return Err(stranger(API)) };
    let state = State::new(*words);
    let target = change(ctx, API, this.0)?;
    target.state = target.state.restored(state);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetPixelFormat。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelFormat";
    let format = target(ctx.dll(), API, this.0)?.format;
    structure(ctx, API, out, &[format.code, format.alpha])
}

/// ID2D1RenderTarget::SetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: どちらも 0 なら 96、どちらも正なら渡した一インチの点の数を持ち、他は変えない @kani(d2d_dots) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetDpi";
    let target = change(ctx, API, this.0)?;
    target.dots = form::dots([across, down], [DPI; 2]).unwrap_or(target.dots);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 横と縦の一インチの点の数を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetDpi";
    let dots = target(ctx.dll(), API, this.0)?.dots;
    write_dots(ctx, API, [across, down], dots)
}

/// 一インチの点の数 `dots` (横、縦) を、二つの出力先 `outs` に書く。
///
/// # 契約
/// - 拒む: NULL の番地なら `NullPointer`
/// - 後: 書ければ戻り、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, [Va; 2], [Real; 2]) -> Result<Reply, End>)]
pub(super) fn write_dots(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, outs: [Va; 2], dots: [Real; 2]) -> Result<Reply, End> {
    given(api, &outs)?;
    for (out, dots) in outs.into_iter().zip(dots) {
        if let Err(raised) = ctx.write_or_raise(out, &dots.bits().to_le_bytes())? {
            return Ok(raised);
        }
    }
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetSize";
    let held = target(ctx.dll(), API, this.0)?;
    let ([width, height], [across, down]) = (held.pixels, held.dots);
    let size = raw([form::dips(width, across), form::dips(height, down)]);
    structure(ctx, API, out, &size)
}

/// ID2D1RenderTarget::GetPixelSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelSize";
    let pixels = target(ctx.dll(), API, this.0)?.pixels;
    structure(ctx, API, out, &pixels)
}

/// ID2D1RenderTarget::GetMaximumBitmapSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 8388608 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_maximum_bitmap_size(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetMaximumBitmapSize";
    target(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(LARGEST))
}

/// ID2D1RenderTarget::IsSupported。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の記述か、合わせた描画先か、使い方か機能の度合いを頼む記述なら `End`
/// - 後: [`supports`] なら 1、他は 0 @kani(d2d_supported_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn is_supported(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::IsSupported";
    given(API, &[properties])?;
    let held = target(ctx.dll(), API, this.0)?;
    let Place::Window { kind, .. } = held.place else { return Err(unsupported(API, D2d1Case::UnmeasuredSupport)) };
    let held = (kind, held.format);
    match ctx.read_or_raise::<[u32; 7]>(properties)? {
        Ok([kind, code, alpha, _, _, 0, 0]) => Ok(Reply::Return(u32::from(supports(held, [kind, code, alpha])))),
        Ok(_) => Err(unsupported(API, D2d1Case::UnmeasuredSupport)),
        Err(raised) => Ok(raised),
    }
}

/// 二つの出力先 `outs` のうち NULL でない方に、印 `tags` の 64 ビットをそれぞれ書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `None`、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, [Va; 2], [u32; 4]) -> Result<Option<Reply>, End>)]
pub(super) fn write_tags(ctx: &mut Ctx<'_, '_, D2d1>, [first, second]: [Va; 2], [a, b, c, d]: [u32; 4]) -> Result<Option<Reply>, End> {
    for (out, tag) in [(first, [a, b]), (second, [c, d])] {
        if out.get() == 0 {
            continue;
        }
        if let Err(raised) = ctx.write_or_raise(out, &le_bytes(&tag))? {
            return Ok(Some(raised));
        }
    }
    Ok(None)
}
