//! 線の書式と描画の状態の方法 (guest/d2dfact.golden の style.*・block.* の行)。

use sake_d2d1_core::places::Table;
use sake_num::{Absent, OrAbsent as _};
use super::D2d1;
use super::factory::{answer, length};
use super::state::{Exchange, exchanged, handed_params};
use super::object::{Body, Object, given, made, stranger};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;

/// ID2D1StrokeStyle1::GetStartCap。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 始めの端 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_start_cap(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetStartCap";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(stroke.start)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetEndCap。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 終わりの端 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_end_cap(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetEndCap";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(stroke.end)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetDashCap。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 点線の端 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_dash_cap(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetDashCap";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(stroke.dash)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetMiterLimit。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 尖りの限りを ST(0) で返す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_miter_limit(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetMiterLimit";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::ReturnSingle(stroke.miter.bits())),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetLineJoin。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 角 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_line_join(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetLineJoin";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(stroke.join)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetDashOffset。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 点線のずれを ST(0) で返す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_dash_offset(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetDashOffset";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::ReturnSingle(stroke.offset.bits())),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetDashStyle。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 点線の種類 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_dash_style(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetDashStyle";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(stroke.style)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetDashesCount。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 点と間の長さの数 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_dashes_count(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetDashesCount";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Stroke(stroke)) => Ok(Reply::Return(length(stroke.dashes.len())?)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1StrokeStyle1::GetDashes。
///
/// # 契約
/// - 拒む: 線の書式のポインタでないか、`count` が 0 でないのに NULL の出力先なら `End`
/// - 後: `count` 個の欄に点と間の長さを書き、足りない分は 0 を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_dashes(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1StrokeStyle1::GetDashes";
    let (_, Body::Stroke(stroke)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let dashes = stroke.dashes.clone();
    for at in 0..count.0 {
        let place = Va::new(Table { base: out.get(), stride: 4 }.at(at));
        let dash = usize::try_from(at).ok().and_then(|at| dashes.get(at)).copied().absent(Absent::PastEnd, 0);
        let reply = answer(ctx, API, place, &[dash])?;
        if let Reply::Raise(_) = reply {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}

/// ID2D1DrawingStateBlock1::GetDescription。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 12 語の記述を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_description(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::GetDescription";
    let (_, Body::Block(state, _)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let values = *state;
    answer(ctx, API, out, &values)
}

/// ID2D1DrawingStateBlock1::SetDescription。
///
/// # 契約
/// - 拒む: 描画の状態のポインタでないか、NULL の記述なら `End`
/// - 後: 12 語の記述をそのまま持つ (列挙の値も確かめない) @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_description(ctx: &mut Ctx<'_, '_, D2d1>, (this, from): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::SetDescription";
    given(API, &[from])?;
    let state = match ctx.read_or_raise::<[u32; 12]>(from)? {
        Ok(state) => state,
        Err(raised) => return Ok(raised),
    };
    let (_, Body::Block(_, params)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let params = *params;
    hold_state(ctx, API, this.0, (state, params))?;
    Ok(Reply::Return(0))
}

/// 描画の状態 `block` の値と描画の設定を `held` にして、前の設定を返す。
///
/// # 契約
/// - 拒む: 描画の状態でなければ `End`
/// - 後: 値と設定を持ち替える。参照の数は呼ぶ側が合わせる @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, ([u32; 12], u32)) -> Result<u32, End>)]
pub(super) fn hold_state(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, block: u32, (state, params): ([u32; 12], u32)) -> Result<u32, End> {
    match ctx.dll_mut().objects.kind_mut(block) {
        Some(Object::Made(_, Body::Block(held, old))) => {
            *held = state;
            Ok(core::mem::replace(old, params))
        }
        _ => Err(stranger(api)),
    }
}

/// ID2D1DrawingStateBlock1::SetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画の状態のポインタでなければ `End`
/// - 後: 設定を持ち替える。新しい設定の参照を一つ足してから、前の設定の参照を返す @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_block_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, params): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::SetTextRenderingParams";
    let params = params.get();
    let (_, Body::Block(state, _)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let state = *state;
    let old = hold_state(ctx, API, this.0, (state, params))?;
    exchanged(ctx, Exchange { new: params, old, refs: 1 })
}

/// ID2D1DrawingStateBlock1::GetTextRenderingParams。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 持っている描画の設定 (無ければ NULL) を書き、設定があれば参照を一つ足す @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::GetTextRenderingParams";
    let (_, Body::Block(_, params)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let params = *params;
    handed_params(ctx, API, out, params)
}
