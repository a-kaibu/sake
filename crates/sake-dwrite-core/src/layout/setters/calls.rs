//! IDWriteTextLayout の、範囲の書式を変える方法と、持つオブジェクトを渡す方法。

use sake_winapi::args::{Bool32, ComObject, EnumNumber, Index, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;

use super::super::calls::{Layouts, layout, not_object};
use super::super::range::TextRange;
use super::super::state::Style;
use super::{E_INVALIDARG, Finish, Plan, S_OK, Sets, Touch, extent_written, styled};
use crate::cases::DwriteCase;
use crate::locales::tagged;
use crate::real;
use crate::strings::STRING_LIMIT;
use crate::tags::lower;

/// 一つの方法の型と、その頼み方。
macro_rules! method {
    ($(#[$doc:meta])* $name:ident($args:ty) = $plan:ident) => {
        $(#[$doc])*
        pub enum $name {}

        impl Sets for $name {
            type Args = $args;

            fn plan(layouts: &mut Layouts<'_>, args: $args) -> Result<Plan, Halt> {
                $plan(layouts, args)
            }
        }
    };
}

type Number = (ComObject, EnumNumber, TextRange);
type Flag = (ComObject, Bool32, TextRange);
type Object = (ComObject, ComObject, TextRange);
type Name = (ComObject, Va, TextRange);
type Given = (ComObject, Index, WordOut, Va);

method!(/** IDWriteTextLayout::SetFontWeight。 */ SetWeight(Number) = weight);
method!(/** IDWriteTextLayout::SetFontStyle。 */ SetStyle(Number) = slant);
method!(/** IDWriteTextLayout::SetFontStretch。 */ SetStretch(Number) = stretch);
method!(/** IDWriteTextLayout::SetFontSize。 */ SetSize((ComObject, SingleBits, TextRange)) = size);
method!(/** IDWriteTextLayout::SetUnderline。 */ SetUnderline(Flag) = underline);
method!(/** IDWriteTextLayout::SetStrikethrough。 */ SetStrikethrough(Flag) = strikethrough);
method!(/** IDWriteTextLayout::SetFontCollection。 */ SetCollection(Object) = collection);
method!(/** IDWriteTextLayout::SetDrawingEffect。 */ SetEffect(Object) = effect);
method!(/** IDWriteTextLayout::SetInlineObject。 */ SetInline(Object) = inline);
method!(/** IDWriteTextLayout::SetTypography。 */ SetTypography(Object) = typography);
method!(/** IDWriteTextLayout::SetFontFamilyName。 */ SetFamilyName(Name) = family);
method!(/** IDWriteTextLayout::SetLocaleName。 */ SetLocaleName(Name) = locale);
method!(/** IDWriteTextLayout1::SetCharacterSpacing。 */ SetSpacing((ComObject, SingleBits, SingleBits, SingleBits, TextRange)) = spacing);
method!(/** IDWriteTextLayout::GetFontCollection。 */ GetCollection(Given) = collection_given);
method!(/** IDWriteTextLayout::GetDrawingEffect。 */ GetEffect(Given) = effect_given);
method!(/** IDWriteTextLayout::GetInlineObject。 */ GetInline(Given) = inline_given);
method!(/** IDWriteTextLayout::GetTypography。 */ GetTypography(Given) = typography_given);

/// 1 から 999 の太さを据える。
fn weight(layouts: &mut Layouts<'_>, (this, value, range): Number) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), (1..=999).contains(&value.0), |style| style.weight = value.0)
}

/// 0 から 2 の傾きを据える。
fn slant(layouts: &mut Layouts<'_>, (this, value, range): Number) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), value.0 <= 2, |style| style.slant = value.0)
}

/// 1 から 9 の幅を据える。
fn stretch(layouts: &mut Layouts<'_>, (this, value, range): Number) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), (1..=9).contains(&value.0), |style| style.stretch = value.0)
}

/// 0 より大きい大きさを据える。
fn size(layouts: &mut Layouts<'_>, (this, value, range): (ComObject, SingleBits, TextRange)) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), real::positive(value.0), |style| style.size = f32::from_bits(value.0))
}

/// 下線の有無 (0 でなければ有り) を据える。
fn underline(layouts: &mut Layouts<'_>, (this, value, range): Flag) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), true, |style| style.underline = value.0 != 0)
}

/// 取り消し線の有無 (0 でなければ有り) を据える。
fn strikethrough(layouts: &mut Layouts<'_>, (this, value, range): Flag) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), true, |style| style.strike = value.0 != 0)
}

/// 書体の集まりか NULL を据える。
fn collection(layouts: &mut Layouts<'_>, (this, value, range): Object) -> Result<Plan, Halt> {
    if value.0 != 0 && !layouts.table.holds_collection(value) {
        return Err(not_object());
    }
    styled(layouts, this, range.words(), true, |style| style.collection = value.0)
}

/// 描画の効果か NULL を据える。
fn effect(layouts: &mut Layouts<'_>, (this, value, range): Object) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), true, |style| style.effect = value.0)
}

/// 行の中のオブジェクトか NULL を据える。
fn inline(layouts: &mut Layouts<'_>, (this, value, range): Object) -> Result<Plan, Halt> {
    styled(layouts, this, range.words(), true, |style| style.inline = value.0)
}

/// NULL (いつもの特徴) は範囲の書式を変えずに据えたことになる。IDWriteFactory::CreateTypography は無いので他は扱わない。
fn typography(layouts: &mut Layouts<'_>, (this, value, range): Object) -> Result<Plan, Halt> {
    if value.0 != 0 {
        return Err(Halt::Refused(DwriteCase::GuestTypography.into()));
    }
    styled(layouts, this, range.words(), true, |_| ())
}

/// 0 で終わる名前の引数。NULL なら `None`。
fn named(layouts: &mut Layouts<'_>, this: ComObject, name: Va) -> Result<Option<Vec<u16>>, Halt> {
    layout(layouts, this)?;
    if name.get() == 0 {
        return Ok(None);
    }
    let units = layouts.guest.wide_string(name, STRING_LIMIT)?.ok_or(Halt::Refused(DwriteCase::LongString.into()))?;
    Ok(Some(units))
}

/// 家族の名前をそのまま据える (集まりに無い名前と空の名前も受ける)。NULL は E_INVALIDARG。
fn family(layouts: &mut Layouts<'_>, (this, name, range): Name) -> Result<Plan, Halt> {
    let Some(family) = named(layouts, this, name)? else { return Ok(Plan::answer(E_INVALIDARG)) };
    styled(layouts, this, range.words(), true, |style| style.family.clone_from(&family))
}

/// 地域の名前の英字を小文字にして据える。NULL と受けない名前は E_INVALIDARG。
fn locale(layouts: &mut Layouts<'_>, (this, name, range): Name) -> Result<Plan, Halt> {
    let Some(mut locale) = named(layouts, this, name)? else { return Ok(Plan::answer(E_INVALIDARG)) };
    let accepted = tagged(&locale);
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    styled(layouts, this, range.words(), accepted, |style| style.locale.clone_from(&locale))
}

/// NaN でない前と後ろの間隔と、負でなく NaN でない最小の送りを据える。
fn spacing(layouts: &mut Layouts<'_>, (this, leading, trailing, least, range): (ComObject, SingleBits, SingleBits, SingleBits, TextRange)) -> Result<Plan, Halt> {
    let accepted = real::number(leading.0) && real::number(trailing.0) && real::not_negative(least.0);
    styled(layouts, this, range.words(), accepted, |style| style.gaps = [leading.0, trailing.0, least.0].map(f32::from_bits))
}

/// 位置の集まりの参照を一つ増やしてから、集まりと書式の同じ範囲を書く。NULL を据えた位置は NULL。
fn collection_given(layouts: &Layouts<'_>, (this, Index(position), out, range): Given) -> Result<Plan, Halt> {
    let span = layout(layouts, this)?.styles.at(position);
    let (collection, extent) = (span.value.collection, span.words());
    let touches = if collection == 0 { Vec::new() } else { vec![Touch::Hold(collection)] };
    Ok(Plan::new(touches, Finish::Collection { out, collection, range, extent }))
}

/// 位置のゲストのオブジェクトと範囲を書いてから、参照を増やす。
fn object_given(layouts: &mut Layouts<'_>, (this, Index(position), out, range): Given, chosen: impl Fn(&Style) -> u32) -> Result<Plan, Halt> {
    let span = layout(layouts, this)?.styles.at(position);
    let (object, extent) = (chosen(span.value), span.words());
    layouts.guest.write(out.at(), &out.encoded(object))?;
    extent_written(layouts, range, extent)?;
    let touches = if object == 0 { Vec::new() } else { vec![Touch::AddRef(object)] };
    Ok(Plan::new(touches, Finish::Answer(S_OK)))
}

/// 位置の描画の効果を渡す。
fn effect_given(layouts: &mut Layouts<'_>, args: Given) -> Result<Plan, Halt> {
    object_given(layouts, args, |style| style.effect)
}

/// 位置の行の中のオブジェクトを渡す。
fn inline_given(layouts: &mut Layouts<'_>, args: Given) -> Result<Plan, Halt> {
    object_given(layouts, args, |style| style.inline)
}

/// 活字の特徴はいつも NULL を渡す。
fn typography_given(layouts: &mut Layouts<'_>, args: Given) -> Result<Plan, Halt> {
    object_given(layouts, args, |_| 0)
}
