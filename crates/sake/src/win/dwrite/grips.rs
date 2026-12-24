//! 文字のレイアウトの書式の範囲が持つ参照: 書体の集まりと、ゲストの描画の効果と行の中のオブジェクト。
//!
//! Windows 実機 (guest/dwlayobj.golden・dwlayheld.golden) の参照の数の規則: 範囲の書式を初めて変えたときから、書式の同じ範囲の一つごとに、
//! 持つものそれぞれの参照が一つある (それまでは形式の集まりの一つだけ)。
//! ゲストのオブジェクトの AddRef と Release は、ゲストのメソッドとして呼ぶ。

use super::Dwrite;
use super::api::answered;
use super::cases::DwriteCase;
use super::collection::families;
use super::held::{dropped, referenced};
use super::layout::spans::Extent;
use super::layout::state::{Layout, Style};
use super::text::given;
use super::textlayout::{layout_at, layout_mut, styled};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::{ComObject, DataLength, Index};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;

/// 範囲の持つ参照の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grip {
    /// 書体の集まり。
    Collection(u32),
    /// ゲストのオブジェクト。
    Guest(u32),
}

/// ゲストのオブジェクトの参照の数の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// AddRef。
    Add,
    /// Release。
    Drop,
}

/// 呼ぶ残りのゲストのオブジェクトの参照の数の変え方と、終わった後の関数の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turns {
    /// 残り (後ろから呼ぶ)。
    rest: Vec<(Turn, u32)>,
    /// 関数の結果。
    value: u32,
}

/// 書式の範囲 `layout` の持つ参照の全て (範囲の順)。
///
/// # 契約
/// - 後: 書式をまだ変えていなければ空。他は範囲ごとの、NULL でない集まり・効果・行の中のオブジェクト @test(sake::guests dwlayheld::the_default_host_matches_windows)
pub(super) fn gripped(layout: &Layout) -> Vec<Grip> {
    let mut grips = Vec::new();
    if !layout.parted {
        return grips;
    }
    for span in layout.styles.all() {
        let Style { collection, effect, inline, .. } = span.value;
        for grip in [Grip::Collection(*collection), Grip::Guest(*effect), Grip::Guest(*inline)] {
            if !matches!(grip, Grip::Collection(0) | Grip::Guest(0)) {
                grips.push(grip);
            }
        }
    }
    grips
}

/// 参照の並び `before` に無く `after` に在るもの (重なりは数で比べる)。
///
/// # 契約
/// - 後: 並び `after` の順の、`before` の同じものと一つずつ組になった後の残り @kani(dwrite_layout_grips)
pub(super) fn gained(before: &[Grip], after: &[Grip]) -> Vec<Grip> {
    let mut paired = before.to_vec();
    let mut left = Vec::new();
    for grip in after {
        match paired.iter().position(|known| known == grip) {
            Some(at) => {
                paired.swap_remove(at);
            }
            None => left.push(*grip),
        }
    }
    left
}

/// レイアウト `this` の書式の範囲 `extent` を `change` で変え、持つ参照の差を数え直す。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。ゲストのオブジェクトの仮想関数の表を読めなければ access violation
/// - 後: 増えた参照を先に増やし、無くなった参照を後で減らして S_OK @test(sake::guests dwlayheld::the_default_host_matches_windows) @test(sake::guests dwlayobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書式を変えた後で、参照を数え直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Extent, _) -> Result<Reply, End>)]
pub(super) fn regripped(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, extent: Extent, change: impl Fn(&mut Style)) -> Result<Reply, End> {
    let layout = layout_mut(ctx, api, this)?;
    let before = gripped(layout);
    layout.parted |= layout.styles.change(extent, change);
    let after = gripped(layout);
    let mut rest = Vec::new();
    for grip in gained(&before, &after) {
        match grip {
            Grip::Collection(collection) => {
                referenced(ctx, api, collection)?;
            }
            Grip::Guest(object) => rest.push((Turn::Add, object)),
        }
    }
    for grip in gained(&after, &before) {
        match grip {
            Grip::Collection(collection) => {
                dropped(ctx, api, collection)?;
            }
            Grip::Guest(object) => rest.push((Turn::Drop, object)),
        }
    }
    rest.reverse();
    turned(ctx, Turns { rest, value: S_OK })
}

/// 残りのゲストのオブジェクトの参照の数を順に変える。
///
/// # 契約
/// - 拒む: 仮想関数の表を読めなければ access violation
/// - 後: 残りの最後の一つの AddRef か Release を呼ぶ (続きもこの関数)。残りが無ければ関数の結果 @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Turns) -> Result<Reply, End>)]
pub(in crate::win) fn turned(ctx: &mut Ctx<'_, '_, Dwrite>, mut turns: Turns) -> Result<Reply, End> {
    let Some((turn, object)) = turns.rest.pop() else { return Ok(Reply::Return(turns.value)) };
    let slot = match turn {
        Turn::Add => 1,
        Turn::Drop => 2,
    };
    Ok(match ctx.method_at(object, slot)? {
        Ok(target) => Reply::Call(Callback { target, args: vec![Arg::Value(object)], then: Then::Turning(turns) }),
        Err(reply) => reply,
    })
}

/// 最後の参照を放したレイアウトの持っていたゲストのオブジェクト `objects` を放して 0 を返す。
///
/// # 契約
/// - 拒む: 仮想関数の表を読めなければ access violation
/// - 後: 並びの順に Release を呼ぶ @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &[Grip]) -> Result<Reply, End>)]
pub(super) fn guests_released(ctx: &mut Ctx<'_, '_, Dwrite>, objects: &[Grip]) -> Result<Reply, End> {
    let guests = objects.iter().rev().filter_map(|grip| match grip {
        Grip::Collection(_) => None,
        Grip::Guest(object) => Some((Turn::Drop, *object)),
    });
    turned(ctx, Turns { rest: guests.collect(), value: 0 })
}

/// IDWriteTextLayout::SetFontCollection。
///
/// # 契約
/// - 拒む: レイアウトか集まりでないポインタなら `End`
/// - 後: 集まりか NULL を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を数え直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetFontCollection";
    if value.0 != 0 {
        families(ctx, API, value.0)?;
    }
    styled(ctx, API, this.0, [first.0, length.0], true, |style| style.collection = value.0)
}

/// IDWriteTextLayout::GetFontCollection。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の集まりの参照を一つ増やしたものと、書式の同じ範囲。NULL を据えた位置は NULL @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::GetFontCollection";
    let layout = layout_at(ctx, API, this.0)?;
    let span = layout.styles.at(position.0);
    let (collection, extent) = (span.value.collection, [span.first, span.end.wrapping_sub(span.first)]);
    if collection != 0 {
        referenced(ctx, API, collection)?;
    }
    let reply = answered(ctx, out, collection)?;
    if matches!(reply, Reply::Return(S_OK)) && range.get() != 0 { given(ctx, range, &extent) } else { Ok(reply) }
}

/// IDWriteTextLayout::SetDrawingEffect。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。仮想関数の表を読めないオブジェクトは access violation
/// - 後: オブジェクトか NULL を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を数え直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_drawing_effect(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetDrawingEffect", this.0, [first.0, length.0], true, |style| style.effect = value.0)
}

/// IDWriteTextLayout::SetInlineObject。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。仮想関数の表を読めないオブジェクトは access violation
/// - 後: オブジェクトか NULL を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を数え直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_inline_object(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetInlineObject", this.0, [first.0, length.0], true, |style| style.inline = value.0)
}

/// IDWriteTextLayout::SetTypography。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、NULL でない活字の特徴なら `End` (IDWriteFactory::CreateTypography は無い)
/// - 後: NULL (いつもの特徴) は範囲の書式を変えずに据えたことになる。答えは [`styled`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を数え直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_typography(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, ComObject, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetTypography";
    if value.0 != 0 {
        return Err(unsupported(API, DwriteCase::GuestTypography));
    }
    styled(ctx, API, this.0, [first.0, length.0], true, |_| ())
}

/// 位置 `position` のゲストのオブジェクトと範囲を書き、参照を増やす。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先と、仮想関数の表を読めないオブジェクトは access violation
/// - 後: `chosen` の選んだオブジェクト (無ければ NULL) と、書式の同じ範囲。オブジェクトの参照が一つ増える @test(sake::guests dwlayobj::the_default_host_matches_windows) @test(sake::guests dwlayheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32), (Va, Va), _) -> Result<Reply, End>)]
fn object_given(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, position): (u32, u32), (out, range): (Va, Va), chosen: impl Fn(&Style) -> u32) -> Result<Reply, End> {
    let span = layout_at(ctx, api, this)?.styles.at(position);
    let (object, extent) = (chosen(span.value), [span.first, span.end.wrapping_sub(span.first)]);
    let mut reply = answered(ctx, out, object)?;
    if matches!(reply, Reply::Return(S_OK)) && range.get() != 0 {
        reply = given(ctx, range, &extent)?;
    }
    if object == 0 || !matches!(reply, Reply::Return(S_OK)) {
        return Ok(reply);
    }
    turned(ctx, Turns { rest: vec![(Turn::Add, object)], value: S_OK })
}

/// IDWriteTextLayout::GetDrawingEffect。
///
/// # 契約
/// - 拒む: [`object_given`] の拒むもの
/// - 後: 位置の描画の効果の、[`object_given`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_drawing_effect(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    object_given(ctx, "IDWriteTextLayout::GetDrawingEffect", (this.0, position.0), (out, range), |style| style.effect)
}

/// IDWriteTextLayout::GetInlineObject。
///
/// # 契約
/// - 拒む: [`object_given`] の拒むもの
/// - 後: 位置の行の中のオブジェクトの、[`object_given`] の答え @test(sake::guests dwlayobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_inline_object(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    object_given(ctx, "IDWriteTextLayout::GetInlineObject", (this.0, position.0), (out, range), |style| style.inline)
}

/// IDWriteTextLayout::GetTypography。
///
/// # 契約
/// - 拒む: [`object_given`] の拒むもの
/// - 後: NULL と、書式の同じ範囲 @test(sake::guests dwlayobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_typography(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    object_given(ctx, "IDWriteTextLayout::GetTypography", (this.0, position.0), (out, range), |_| 0)
}
