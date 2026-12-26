//! 文字のレイアウト (IDWriteTextLayout) を作る工場の方法と、範囲ごとの書式の設定と取得。
//!
//! 範囲と値の決まりは Windows 実機 (guest/dwrange.golden) で測った。全体の形式の方法は [`super::text`] が形式と共に受ける。

use super::api::{E_INVALIDARG, made, thrown};
use super::cases::DwriteCase;
use super::factory::{begun, string};
use super::grips::regripped;
use super::held::{kind_at, referenced};
use super::layout::spans::{Extent, Requested};
use super::layout::state::{Compatible, Layout, Style};
use sake_dwrite_core::tags::lower;
use super::locale::{tagged};
use super::object::Kind;
use super::text::{given, measured, name_written, read_items, taken};
use super::{Dwrite, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, DataLength, EnumNumber, Index, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::ole32::com::S_OK;

/// レイアウト `this`。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 状態を貸す @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn layout_at<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Layout, End> {
    let Kind::Layout(layout) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(layout)
}

/// レイアウト `this` を、書き換えられる形で借りる。測った寸法は忘れる。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 状態を貸す @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で、区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32, Va), (Va, u32), [u32; 2], Option<Compatible>) -> Result<Reply, End>)]
fn laid_out(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, format, out): (u32, u32, Va), (string, length): (Va, u32), sides: [u32; 2], compatible: Option<Compatible>) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`laid_out`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, Va)) -> Result<Reply, End>)]
pub(super) fn create_text_layout(ctx: &mut Ctx<'_, '_, Dwrite>, (this, string, length, format, width, height, out): (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, Va)) -> Result<Reply, End> {
    laid_out(ctx, "IDWriteFactory::CreateTextLayout", (this.0, format.0, out), (string, length.0), [width.0, height.0], None)
}

/// IDWriteFactory::CreateGdiCompatibleTextLayout。
///
/// # 契約
/// - 拒む: [`laid_out`] の拒むもの。読めない変換は access violation
/// - 後: 出力先を NULL にする。NaN の画素の数は E_INVALIDARG。他は GDI に合わせた寸法のレイアウト (NULL の変換は変えない行列) @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`laid_out`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, SingleBits, Va, Bool32, Va)) -> Result<Reply, End>)]
pub(super) fn create_gdi_compatible_text_layout(ctx: &mut Ctx<'_, '_, Dwrite>, (this, string, length, format, width, height, scale, transform, natural, out): (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, SingleBits, Va, Bool32, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`regripped`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_max_height(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let [_, side] = layout_at(ctx, "IDWriteTextLayout::GetMaxHeight", this.0)?.sides;
    Ok(Reply::ReturnSingle(side))
}

/// IDWriteTextLayout::SetFontWeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 999 の太さを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontWeight", this.0, [first.0, length.0], (1..=999).contains(&value.0), |style| style.weight = value.0)
}

/// IDWriteTextLayout::GetFontWeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の太さと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontWeight", (this.0, position.0), (&[out], range), |style| vec![style.weight])
}

/// IDWriteTextLayout::SetFontStyle。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 から 2 の傾きを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStyle", this.0, [first.0, length.0], value.0 <= 2, |style| style.slant = value.0)
}

/// IDWriteTextLayout::GetFontStyle。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の傾きと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontStyle", (this.0, position.0), (&[out], range), |style| vec![style.slant])
}

/// IDWriteTextLayout::SetFontStretch。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 9 の幅を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStretch", this.0, [first.0, length.0], (1..=9).contains(&value.0), |style| style.stretch = value.0)
}

/// IDWriteTextLayout::GetFontStretch。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の幅と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontStretch", (this.0, position.0), (&[out], range), |style| vec![style.stretch])
}

/// IDWriteTextLayout::SetFontSize。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 より大きい大きさを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, SingleBits, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontSize", this.0, [first.0, length.0], real::positive(value.0), |style| style.size = f32::from_bits(value.0))
}

/// IDWriteTextLayout::GetFontSize。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の大きさと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontSize", (this.0, position.0), (&[out], range), |style| vec![style.size.to_bits()])
}

/// IDWriteTextLayout::SetUnderline。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の下線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_underline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetUnderline", this.0, [first.0, length.0], true, |style| style.underline = value.0 != 0)
}

/// IDWriteTextLayout::GetUnderline。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の下線と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_underline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetUnderline", (this.0, position.0), (&[out], range), |style| vec![u32::from(style.underline)])
}

/// IDWriteTextLayout::SetStrikethrough。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の取り消し線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_strikethrough(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetStrikethrough", this.0, [first.0, length.0], true, |style| style.strike = value.0 != 0)
}

/// IDWriteTextLayout::GetStrikethrough。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の取り消し線と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_strikethrough(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetStrikethrough", (this.0, position.0), (&[out], range), |style| vec![u32::from(style.strike)])
}

/// 0 で終わる名前の引数を読む。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`
/// - 後: 名前の単位。NULL なら E_INVALIDARG、読めなければ access violation の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
fn named(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, name: Va) -> Result<Result<Vec<u16>, Reply>, End> {
    layout_at(ctx, api, this)?;
    if name.get() == 0 { Ok(Err(Reply::Return(E_INVALIDARG))) } else { string(ctx, api, name) }
}

/// IDWriteTextLayout::SetFontFamilyName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`。読めない名前は access violation
/// - 後: 名前をそのまま範囲に据えて S_OK (集まりに無い名前と空の名前も受ける)。NULL は E_INVALIDARG、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, first, length): (ComObject, Va, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetFontFamilyName";
    match named(ctx, API, this.0, name)? {
        Ok(family) => styled(ctx, API, this.0, [first.0, length.0], true, |style| style.family.clone_from(&family)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteTextLayout::SetLocaleName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`。読めない名前は access violation
/// - 後: 名前の英字を小文字にして範囲に据えて S_OK。NULL と、受けない地域の名前 ([`tagged`]) は E_INVALIDARG、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_range_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, first, length): (ComObject, Va, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetLocaleName";
    let mut locale = match named(ctx, API, this.0, name)? {
        Ok(locale) => locale,
        Err(reply) => return Ok(reply),
    };
    let accepted = tagged(&locale);
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    styled(ctx, API, this.0, [first.0, length.0], accepted, |style| style.locale.clone_from(&locale))
}

/// IDWriteTextLayout::GetFontFamilyNameLength。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の書体の家族の名前の長さ (終わりの 0 を含めない) と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_family_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::GetFontFamilyNameLength";
    let length = measured(layout_at(ctx, API, this.0)?.styles.at(position.0).value.family.len())?;
    style_given(ctx, API, (this.0, position.0), (&[out], range), |_| vec![length])
}

/// 位置 `position` の書式から `named` の選ぶ名前を `name` へ写す。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32), (Va, u32, Va), _) -> Result<Reply, End>)]
fn style_named(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, position): (u32, u32), (name, size, range): (Va, u32, Va), named: impl Fn(&Style) -> Vec<u16>) -> Result<Reply, End> {
    let units = named(layout_at(ctx, api, this)?.styles.at(position).value);
    let reply = name_written(ctx, units, (name, size))?;
    if matches!(reply, Reply::Return(S_OK)) { style_given(ctx, api, (this, position), (&[], range), |_| Vec::new()) } else { Ok(reply) }
}

/// IDWriteTextLayout::GetFontFamilyName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 位置の書体の家族の名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, name, size, range): (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    style_named(ctx, "IDWriteTextLayout::GetFontFamilyName", (this.0, position.0), (name, size.0, range), |style| style.family.clone())
}

/// IDWriteTextLayout::GetLocaleNameLength。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の地域の名前の長さ (終わりの 0 を含めない) と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_locale_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::GetLocaleNameLength";
    let length = measured(layout_at(ctx, API, this.0)?.styles.at(position.0).value.locale.len())?;
    style_given(ctx, API, (this.0, position.0), (&[out], range), |_| vec![length])
}

/// IDWriteTextLayout::GetLocaleName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 位置の地域の名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_range_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, name, size, range): (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    style_named(ctx, "IDWriteTextLayout::GetLocaleName", (this.0, position.0), (name, size.0, range), |style| style.locale.clone())
}

/// IDWriteTextLayout1::SetCharacterSpacing。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: NaN でない前と後ろの間隔と、負でなく NaN でない最小の送りを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`styled`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, SingleBits, Index, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_character_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, leading, trailing, least, first, length): (ComObject, SingleBits, SingleBits, SingleBits, Index, DataLength)) -> Result<Reply, End> {
    let accepted = real::number(leading.0) && real::number(trailing.0) && real::not_negative(least.0);
    styled(ctx, "IDWriteTextLayout1::SetCharacterSpacing", this.0, [first.0, length.0], accepted, |style| style.gaps = [leading.0, trailing.0, least.0].map(f32::from_bits))
}

/// IDWriteTextLayout1::GetCharacterSpacing。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の前と後ろの間隔と最小の送りと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_character_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, leading, trailing, least, range): (ComObject, Index, Va, Va, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout1::GetCharacterSpacing", (this.0, position.0), (&[leading, trailing, least], range), |style| style.gaps.map(f32::to_bits).to_vec())
}
