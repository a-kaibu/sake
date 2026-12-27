//! 文字のレイアウト (IDWriteTextLayout) を作る工場の方法と、範囲ごとの書式の設定と取得。
//!
//! 範囲と値の決まりは Windows 実機 (guest/dwrange.golden) で測った。全体の形式の方法は [`super::text`] が形式と共に受ける。

use sake::win::portable::WordOut;
use super::api::{E_INVALIDARG, made, thrown};
use super::cases::DwriteCase;
use super::factory::begun;
use super::grips::regripped;
use super::held::{kind_at, referenced};
use super::layout::spans::{Extent, Requested};
use super::layout::state::{Compatible, Layout, Style};
use super::object::Kind;
use super::text::{given, read_items, taken};
use super::{Dwrite, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, DataLength, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::ole32::com::S_OK;

mod names;
mod ranges;

pub(super) use names::{get_character_spacing, get_range_font_family_name, get_range_font_family_name_length, get_range_locale_name, get_range_locale_name_length, set_character_spacing, set_range_font_family_name, set_range_locale_name};
pub(super) use ranges::{get_range_font_size, get_range_font_stretch, get_range_font_style, get_range_font_weight, get_range_strikethrough, get_range_underline, set_range_font_size, set_range_font_stretch, set_range_font_style, set_range_font_weight, set_range_strikethrough, set_range_underline};

/// レイアウト `this`。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 状態を貸す @test(sake::guests dwrange::the_default_host_matches_windows)
pub(super) fn layout_at<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Layout, End> {
    let Kind::Layout(layout) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(layout)
}

/// レイアウト `this` を、書き換えられる形で借りる。測った寸法は忘れる。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 状態を貸す @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<&mut Layout, End>)]
pub(super) fn layout_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a mut Layout, End> {
    let Some(Kind::Layout(layout)) = ctx.dll_mut().objects.kind_mut(this) else { return Err(unsupported(api, DwriteCase::NotObject)) };
    layout.measured = None;
    Ok(layout)
}

/// レイアウトを作り、出力先へ書く。
///
/// # 契約
/// - 拒む: 工場か形式でないポインタなら `End`。書けない出力先と読めない文字列は access violation
/// - 後: まず出力先を NULL にする。NULL の文字列は投げて失敗する E_INVALIDARG。NULL の形式、負か NaN の幅か高さは E_INVALIDARG。他は、形式を写し、集まりと工場の参照を一つずつ持つ新しいレイアウト @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32, WordOut), (Va, u32), [u32; 2], Option<Compatible>) -> Result<Reply, End>)]
fn laid_out(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, format, out): (u32, u32, WordOut), (string, length): (Va, u32), sides: [u32; 2], compatible: Option<Compatible>) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, this, out)? {
        return Ok(reply);
    }
    if string.get() == 0 {
        return thrown(ctx);
    }
    if format == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Kind::Format(shape) = kind_at(ctx, api, format)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    let shape = shape.clone();
    let text = match read_items(ctx, string, (length, size_of::<u16>()))? {
        Ok(bytes) => bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect(),
        Err(reply) => return Ok(reply),
    };
    let (collection, sign) = (shape.collection, shape.sign);
    let Some(layout) = Layout::new((this, shape), text, sides, compatible) else { return Ok(Reply::Return(E_INVALIDARG)) };
    referenced(ctx, api, collection)?;
    referenced(ctx, api, this)?;
    let reply = made(ctx, out, Kind::Layout(Box::new(layout)))?;
    if sign != 0 && matches!(reply, Reply::Return(S_OK)) { methods(ctx, vec![Method::add_ref(sign)], S_OK) } else { Ok(reply) }
}

/// IDWriteFactory::CreateTextLayout。
///
/// # 契約
/// - 拒む: [`laid_out`] の拒むもの
/// - 後: 設計の寸法のレイアウト @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`laid_out`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, WordOut)) -> Result<Reply, End>)]
pub(super) fn create_text_layout(ctx: &mut Ctx<'_, '_, Dwrite>, (this, string, length, format, width, height, out): (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, WordOut)) -> Result<Reply, End> {
    laid_out(ctx, "IDWriteFactory::CreateTextLayout", (this.0, format.0, out), (string, length.0), [width.0, height.0], None)
}

/// IDWriteFactory::CreateGdiCompatibleTextLayout。
///
/// # 契約
/// - 拒む: [`laid_out`] の拒むもの。読めない変換は access violation
/// - 後: 出力先を NULL にする。NaN の画素の数は E_INVALIDARG。他は GDI に合わせた寸法のレイアウト (NULL の変換は変えない行列) @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`laid_out`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, SingleBits, Va, Bool32, WordOut)) -> Result<Reply, End>)]
pub(super) fn create_gdi_compatible_text_layout(ctx: &mut Ctx<'_, '_, Dwrite>, (this, string, length, format, width, height, scale, transform, natural, out): (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, SingleBits, Va, Bool32, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::CreateGdiCompatibleTextLayout";
    if let Err(reply) = begun(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    if !real::number(scale.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let matrix = if transform.get() == 0 {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    } else {
        match ctx.read_or_raise::<[u32; 6]>(transform)? {
            Ok(words) => words.map(f32::from_bits),
            Err(reply) => return Ok(reply),
        }
    };
    let compatible = Compatible { scale: f32::from_bits(scale.0), matrix, natural: natural.0 != 0 };
    laid_out(ctx, API, (this.0, format.0, out), (string, length.0), [width.0, height.0], Some(compatible))
}

/// レイアウト `this` の位置 `first` から `length` の書式を `change` で変える。`accepted` は値を受けるか。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 受けない値と、初めと長さの和が 32 ビットに収まらない範囲は E_INVALIDARG。他は範囲の書式だけを変えて S_OK。文字列の外の範囲も受ける @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`regripped`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, [u32; 2], bool, _) -> Result<Reply, End>)]
pub(super) fn styled(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, [first, length]: [u32; 2], accepted: bool, change: impl Fn(&mut Style)) -> Result<Reply, End> {
    layout_at(ctx, api, this)?;
    match Extent::new(Requested { first, length }).filter(|_| accepted) {
        Some(extent) => regripped(ctx, api, this, extent, change),
        None => Ok(taken(false)),
    }
}

/// 位置 `position` の書式の値と範囲を書く。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: `value` が選んだ語の並びと、NULL でなければ書式の同じ範囲の初めと長さ。文字列の外の位置も受ける @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32), (&[Va], Va), _) -> Result<Reply, End>)]
fn style_given(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, position): (u32, u32), (outs, range): (&[Va], Va), value: impl Fn(&Style) -> Vec<u32>) -> Result<Reply, End> {
    let span = layout_at(ctx, api, this)?.styles.at(position);
    let (words, extent) = (value(span.value), span.words());
    for (out, word) in outs.iter().zip(words) {
        if let Err(reply) = ctx.write_or_raise(*out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    if range.get() == 0 { Ok(taken(true)) } else { given(ctx, range, &extent) }
}

/// IDWriteTextLayout::SetMaxWidth。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 負でなく NaN でない幅なら据えて S_OK、他は E_INVALIDARG @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_max_width(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, SingleBits)) -> Result<Reply, End> {
    let accepted = real::not_negative(value.0);
    let layout = layout_mut(ctx, "IDWriteTextLayout::SetMaxWidth", this.0)?;
    if accepted {
        let [_, height] = layout.sides;
        layout.sides = [value.0, height];
    }
    Ok(taken(accepted))
}

/// IDWriteTextLayout::GetMaxWidth。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 据えた幅 (小数の戻り値) @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_max_width(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [side, _] = layout_at(ctx, "IDWriteTextLayout::GetMaxWidth", this.0)?.sides;
    Ok(Reply::ReturnSingle(side))
}

/// IDWriteTextLayout::SetMaxHeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 負でなく NaN でない高さなら据えて S_OK、他は E_INVALIDARG @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(super) fn set_max_height(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, SingleBits)) -> Result<Reply, End> {
    let accepted = real::not_negative(value.0);
    let layout = layout_mut(ctx, "IDWriteTextLayout::SetMaxHeight", this.0)?;
    if accepted {
        let [width, _] = layout.sides;
        layout.sides = [width, value.0];
    }
    Ok(taken(accepted))
}

/// IDWriteTextLayout::GetMaxHeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 据えた高さ (小数の戻り値) @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_max_height(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [_, side] = layout_at(ctx, "IDWriteTextLayout::GetMaxHeight", this.0)?.sides;
    Ok(Reply::ReturnSingle(side))
}
