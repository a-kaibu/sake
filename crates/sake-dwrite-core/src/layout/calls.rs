//! レイアウトの、範囲の書式を読む方法と、大きさの方法。範囲と値の決まりは Windows 実機 (guest/dwrange.golden) で測った。

use sake_winapi::args::{ComObject, DataLength, Index, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::state::{Layout, Style};
use crate::cases::DwriteCase;
use crate::real;
use crate::strings::name_written;
use crate::format::Room;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// オブジェクトの表の、レイアウトの引き方。
pub trait Table {
    /// ポインタ `this` のレイアウト。
    fn layout(&self, this: ComObject) -> Option<&Layout>;
    /// ポインタ `this` のレイアウトを、書き換えられる形で。測った寸法は忘れる。
    fn layout_mut(&mut self, this: ComObject) -> Option<&mut Layout>;
    /// ポインタ `this` が書体の集まりか。
    fn holds_collection(&self, this: ComObject) -> bool;
}

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリ。
pub struct Layouts<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

pub(crate) fn not_object() -> Halt {
    Halt::Refused(DwriteCase::NotObject.into())
}

pub(crate) fn layout<'a>(layouts: &'a Layouts<'_>, this: ComObject) -> Result<&'a Layout, Halt> {
    layouts.table.layout(this).ok_or_else(not_object)
}

fn words_written(guest: &mut Guest<'_>, outs: &[Va], words: &[u32]) -> Result<(), Halt> {
    for (out, word) in outs.iter().zip(words) {
        guest.write(*out, &word.to_le_bytes())?;
    }
    Ok(())
}

/// 位置 `position` の書式の値を `outs` へ、NULL でない `range` へ同じ書式の範囲の初めと長さを書いて S_OK。
///
/// # 契約
/// - 拒む: レイアウトでないポインタは扱わない使い方。書けない出力先は access violation
/// - 後: `value` が選んだ語の並びを順に書き、NULL でなければ範囲を書く。文字列の外の位置も受ける @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
fn style_given(layouts: &mut Layouts<'_>, (this, position): (ComObject, u32), (outs, range): (&[Va], Va), value: impl Fn(&Style) -> Vec<u32>) -> Result<Answer, Halt> {
    let span = layout(layouts, this)?.styles.at(position);
    let (words, extent) = (value(span.value), span.words());
    words_written(&mut layouts.guest, outs, &words)?;
    if range.get() != 0 {
        let bytes: Vec<u8> = extent.iter().flat_map(|word| word.to_le_bytes()).collect();
        layouts.guest.write(range, &bytes)?;
    }
    Ok(Answer::new(S_OK))
}

/// 範囲の書式の一つの語を返す方法の引数: 位置と出力先と範囲の出力先。
type One = (ComObject, Index, Va, Va);

fn one_given(mut layouts: Layouts<'_>, (this, Index(position), out, range): One, value: impl Fn(&Style) -> u32) -> Result<Answer, Halt> {
    style_given(&mut layouts, (this, position), (&[out], range), |style| vec![value(style)])
}

/// IDWriteTextLayout::GetFontWeight。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の太さと範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_weight(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| style.weight)
}

/// IDWriteTextLayout::GetFontStyle。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の傾きと範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_style(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| style.slant)
}

/// IDWriteTextLayout::GetFontStretch。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の幅と範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_stretch(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| style.stretch)
}

/// IDWriteTextLayout::GetFontSize。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の大きさと範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_size(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| style.size.to_bits())
}

/// IDWriteTextLayout::GetUnderline。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の下線の有無と範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_underline(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| u32::from(style.underline))
}

/// IDWriteTextLayout::GetStrikethrough。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の取り消し線の有無と範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_strikethrough(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    one_given(layouts, args, |style| u32::from(style.strike))
}

/// IDWriteTextLayout1::GetCharacterSpacing。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の字の間の 3 つの値と範囲を書く @test(tests::the_range_of_a_style_is_read) @test(sake::guests dwspacing::the_default_host_matches_windows)
pub fn get_character_spacing(mut layouts: Layouts<'_>, (this, Index(position), leading, trailing, least, range): (ComObject, Index, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    style_given(&mut layouts, (this, position), (&[leading, trailing, least], range), |style| style.gaps.map(f32::to_bits).to_vec())
}

/// 名前の長さ (終わりの 0 を含めない) と範囲を書く。
fn length_given(mut layouts: Layouts<'_>, (this, Index(position), out, range): One, name: impl Fn(&Style) -> &[u16]) -> Result<Answer, Halt> {
    let length = u32::try_from(name(layout(&layouts, this)?.styles.at(position).value).len()).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))?;
    style_given(&mut layouts, (this, position), (&[out], range), |_| vec![length])
}

/// IDWriteTextLayout::GetFontFamilyNameLength。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置のファミリーの名前の長さと範囲を書く @test(tests::names_of_a_range_are_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_family_name_length(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    length_given(layouts, args, |style| &style.family)
}

/// IDWriteTextLayout::GetLocaleNameLength。
///
/// # Errors
/// レイアウトでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 位置の地域の名前の長さと範囲を書く @test(tests::names_of_a_range_are_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_locale_name_length(layouts: Layouts<'_>, args: One) -> Result<Answer, Halt> {
    length_given(layouts, args, |style| &style.locale)
}

/// 範囲の名前を写す方法の引数: 位置と入れ物と大きさと範囲の出力先。
type Named = (ComObject, Index, Va, DataLength, Va);

/// 名前を入れ物へ写し、写せたら範囲を書く。
///
/// # 契約
/// - 拒む: レイアウトでないポインタと NULL の入れ物は扱わない使い方。書けない入れ物は access violation
/// - 後: [`name_written`] の写し方で、S_OK のときだけ範囲を書く @test(tests::names_of_a_range_are_read) @test(sake::guests dwrange::the_default_host_matches_windows)
fn name_given(mut layouts: Layouts<'_>, (this, Index(position), out, size, range): Named, name: impl Fn(&Style) -> Vec<u16>) -> Result<Answer, Halt> {
    let units = name(layout(&layouts, this)?.styles.at(position).value);
    if out.get() == 0 {
        return Err(Halt::Refused(DwriteCase::NullNameBuffer.into()));
    }
    let answer = name_written(&mut layouts.guest, units, (out, Room(size.0)))?;
    if answer.value == S_OK { style_given(&mut layouts, (this, position), (&[], range), |_| Vec::new()) } else { Ok(answer) }
}

/// IDWriteTextLayout::GetFontFamilyName。
///
/// # Errors
/// レイアウトでないポインタ。NULL の入れ物と書けない入れ物。
///
/// # 契約
/// - 後: 位置のファミリーの名前を写し、写せたら範囲を書く @test(tests::names_of_a_range_are_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_font_family_name(layouts: Layouts<'_>, args: Named) -> Result<Answer, Halt> {
    name_given(layouts, args, |style| style.family.clone())
}

/// IDWriteTextLayout::GetLocaleName。
///
/// # Errors
/// レイアウトでないポインタ。NULL の入れ物と書けない入れ物。
///
/// # 契約
/// - 後: 位置の地域の名前を写し、写せたら範囲を書く @test(tests::names_of_a_range_are_read) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_range_locale_name(layouts: Layouts<'_>, args: Named) -> Result<Answer, Halt> {
    name_given(layouts, args, |style| style.locale.clone())
}

/// レイアウトの大きさの片方を、受ける値なら据える。
///
/// # 契約
/// - 拒む: レイアウトでないポインタは扱わない使い方
/// - 後: 負でない値なら据えて S_OK、他は何も変えずに E_INVALIDARG。どちらでも測った寸法は忘れる @test(tests::a_size_is_kept_only_when_accepted) @test(sake::guests dwrange::the_default_host_matches_windows)
fn sized(layouts: Layouts<'_>, this: ComObject, side: usize, value: SingleBits) -> Result<Answer, Halt> {
    let accepted = real::not_negative(value.0);
    let layout = layouts.table.layout_mut(this).ok_or_else(not_object)?;
    if let Some(kept) = layout.sides.get_mut(side).filter(|_| accepted) {
        *kept = value.0;
    }
    Ok(Answer::new(if accepted { S_OK } else { E_INVALIDARG }))
}

/// IDWriteTextLayout::SetMaxWidth。
///
/// # Errors
/// レイアウトでないポインタ。
///
/// # 契約
/// - 後: 負でない幅を据える @test(tests::a_size_is_kept_only_when_accepted) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn set_max_width(layouts: Layouts<'_>, (this, value): (ComObject, SingleBits)) -> Result<Answer, Halt> {
    sized(layouts, this, 0, value)
}

/// IDWriteTextLayout::SetMaxHeight。
///
/// # Errors
/// レイアウトでないポインタ。
///
/// # 契約
/// - 後: 負でない高さを据える @test(tests::a_size_is_kept_only_when_accepted) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn set_max_height(layouts: Layouts<'_>, (this, value): (ComObject, SingleBits)) -> Result<Answer, Halt> {
    sized(layouts, this, 1, value)
}

/// IDWriteTextLayout::GetMaxWidth。
///
/// # Errors
/// レイアウトでないポインタ。
///
/// # 契約
/// - 後: 幅の語を単精度で返す @test(tests::a_size_is_kept_only_when_accepted) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_max_width(layouts: Layouts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [width, _] = layout(&layouts, this)?.sides;
    Ok(Answer::single(width))
}

/// IDWriteTextLayout::GetMaxHeight。
///
/// # Errors
/// レイアウトでないポインタ。
///
/// # 契約
/// - 後: 高さの語を単精度で返す @test(tests::a_size_is_kept_only_when_accepted) @test(sake::guests dwrange::the_default_host_matches_windows)
pub fn get_max_height(layouts: Layouts<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let [_, height] = layout(&layouts, this)?.sides;
    Ok(Answer::single(height))
}
