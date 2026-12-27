//! 名前と行の間隔の読み書きと、軸の値の数と代わりのフォントの方法。

use sake_winapi::args::{ComObject, DataLength, EnumNumber, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::calls::{E_INVALIDARG, Formats, S_OK, Table, not_object};
use super::{Format, Room, Spacing};
use crate::cases::DwriteCase;
use crate::strings::name_written;

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリ。
pub struct Memory<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// ポインタ `this` の形式。
pub(super) fn found(table: &dyn Table, this: ComObject) -> Result<&Format, Halt> {
    table.format(this).ok_or_else(not_object)
}

/// 単位の数を、ゲストの 32 ビットの数で返す答え。
fn counted(units: &[u16]) -> Result<Answer, Halt> {
    u32::try_from(units.len()).map(Answer::new).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))
}

/// IDWriteTextFormat::GetFontFamilyNameLength。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: ファミリーの名前 (渡されたまま) の、終わりの 0 を含めない長さ @test(tests::names_are_counted_and_copied) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_family_name_length(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    counted(&found(table.0, this)?.family)
}

/// IDWriteTextFormat::GetLocaleNameLength。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 地域の名前 (英字は小文字) の、終わりの 0 を含めない長さ @test(tests::names_are_counted_and_copied) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_locale_name_length(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    counted(&found(table.0, this)?.locale)
}

/// 名前 `units` を写し先へ写す。NULL の写し先は扱わない使い方。
///
/// # 契約
/// - 拒む: 写し先が NULL なら扱わない使い方。書けなければ access violation
/// - 後: [`name_written`] の写し方 @test(tests::names_are_counted_and_copied) @test(sake::guests dwformat::the_default_host_matches_windows)
fn copied(guest: &mut Guest<'_>, units: Vec<u16>, (out, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Err(Halt::Refused(DwriteCase::NullNameBuffer.into()));
    }
    name_written(guest, units, (out, Room(size.0)))
}

/// IDWriteTextFormat::GetFontFamilyName。
///
/// # Errors
/// 形式でないポインタ。NULL の写し先と書けない写し先。
///
/// # 契約
/// - 後: ファミリーの名前 (渡されたまま) を写す @test(tests::names_are_counted_and_copied) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_family_name(mut memory: Memory<'_>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let units = found(memory.table, this)?.family.clone();
    copied(&mut memory.guest, units, (out, size))
}

/// IDWriteTextFormat::GetLocaleName。
///
/// # Errors
/// 形式でないポインタ。NULL の写し先と書けない写し先。
///
/// # 契約
/// - 後: 地域の名前 (英字は小文字) を写す @test(tests::names_are_counted_and_copied) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_locale_name(mut memory: Memory<'_>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let units = found(memory.table, this)?.locale.clone();
    copied(&mut memory.guest, units, (out, size))
}

/// 受ける間隔なら `this` に据える。
///
/// # 契約
/// - 拒む: 形式でないポインタなら扱わない使い方
/// - 後: 受ける間隔なら据えて S_OK、他は何も変えずに E_INVALIDARG @test(tests::a_line_spacing_is_kept_only_when_accepted) @test(sake::guests dwformat::the_default_host_matches_windows)
fn spaced(table: &mut dyn Table, this: ComObject, spacing: Spacing) -> Result<Answer, Halt> {
    let format = table.format_mut(this).ok_or_else(not_object)?;
    if !spacing.accepted() {
        return Ok(Answer::new(E_INVALIDARG));
    }
    format.spacing = spacing;
    Ok(Answer::new(S_OK))
}

/// IDWriteTextFormat::SetLineSpacing。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら、前に置く割合とフォントの間隔の使い方を 0 にして据えて S_OK、他は E_INVALIDARG @test(tests::a_line_spacing_is_kept_only_when_accepted) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_line_spacing(table: Formats<'_>, (this, method, height, baseline): (ComObject, EnumNumber, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    spaced(table.0, this, Spacing::of([method.0, height.0, baseline.0, 0, 0]))
}

/// IDWriteTextFormat::GetLineSpacing。
///
/// # Errors
/// 形式でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 決め方・高さ・基線を順に書いて S_OK @test(tests::a_line_spacing_is_kept_only_when_accepted) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_line_spacing(mut memory: Memory<'_>, (this, method, height, baseline): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let [first, second, third, ..] = found(memory.table, this)?.spacing.words();
    for (out, word) in [(method, first), (height, second), (baseline, third)] {
        memory.guest.write(out, &word.to_le_bytes())?;
    }
    Ok(Answer::new(S_OK))
}

/// IDWriteTextFormat2::SetLineSpacing。
///
/// # Errors
/// 形式でないポインタ。読めない値。
///
/// # 契約
/// - 後: 受ける五つの値なら据えて S_OK。NULL と受けない値は E_INVALIDARG @test(tests::a_line_spacing_is_kept_only_when_accepted) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_line_spacing_2(mut memory: Memory<'_>, (this, options): (ComObject, Va)) -> Result<Answer, Halt> {
    found(memory.table, this)?;
    if options.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let mut words = [0_u32; 5];
    let bytes: [u8; 20] = memory.guest.read(options)?;
    for (word, four) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*four);
    }
    spaced(memory.table, this, Spacing::of(words))
}

/// IDWriteTextFormat2::GetLineSpacing。
///
/// # Errors
/// 形式でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 五つの値を書いて S_OK @test(tests::a_line_spacing_is_kept_only_when_accepted) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_line_spacing_2(mut memory: Memory<'_>, (this, options): (ComObject, Va)) -> Result<Answer, Halt> {
    let words = found(memory.table, this)?.spacing.words();
    memory.guest.write(options, &words.map(u32::to_le_bytes).concat())?;
    Ok(Answer::new(S_OK))
}

/// IDWriteTextFormat::SetFontFallback。
///
/// # Errors
/// 形式でないポインタ。NULL でない代わりのフォント。
///
/// # 契約
/// - 後: NULL (機械の代わりのフォント) を据えて S_OK @test(tests::only_the_machine_fallback_is_set) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_font_fallback(table: Formats<'_>, (this, fallback): (ComObject, ComObject)) -> Result<Answer, Halt> {
    found(table.0, this)?;
    if fallback.0 != 0 {
        return Err(Halt::Refused(DwriteCase::GuestFallback.into()));
    }
    Ok(Answer::new(S_OK))
}

/// IDWriteTextFormat::GetFontAxisValueCount。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 据えた軸の値の数 (CreateTextFormat の形式は 0) @test(tests::only_the_machine_fallback_is_set) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_axis_value_count(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    found(table.0, this)?;
    Ok(Answer::new(0))
}
