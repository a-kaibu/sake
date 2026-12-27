//! 地域ごとの文字列 (IDWriteLocalizedStrings) の方法と、名前を呼び出し元の入れ物へ写す写し方。

use sake_kernel32_core::ctype::upper;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::DwriteCase;
use crate::format::{Copy, Room, copy};

/// 地域の名前と、その地域の文字列 (UTF-16) の並び: IDWriteLocalizedStrings の中身。
pub type Texts = Vec<(String, Vec<u16>)>;

/// 0 で終わる文字列の引数を読む単位の上限。
pub const STRING_LIMIT: usize = 0x10_0000;

/// S_OK。
const S_OK: u32 = 0;
/// E_FAIL: 並びの外の番号。
const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 入れ物が足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
pub const SHORT_BUFFER: u32 = 0x8007_007A;

/// オブジェクトの表の、文字列の引き方。
pub trait Table {
    /// ポインタ `this` の文字列の並び。文字列のポインタでなければ `None`。
    fn texts(&self, this: ComObject) -> Option<&Texts>;
}

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリ。
pub struct Strings<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 名前 `name` と単位の並び `given` が、大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: 単位ごとの大文字の写しが全て同じなら真 @test(tests::names_compare_without_ascii_case)
#[must_use]
pub fn alike(name: &str, given: &[u16]) -> bool {
    name.encode_utf16().map(upper).eq(given.iter().copied().map(upper))
}

/// 単位の数を、ゲストの 32 ビットの数で。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反 (ゲストの 32 ビットの空間から読む名前は収まる)
/// - 後: 同じ数 @test(tests::a_count_is_the_same_number)
pub(crate) fn counted(length: usize) -> Result<u32, Halt> {
    u32::try_from(length).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))
}

/// 名前 `units` を `room` 単位の入れ物 `out` へ写す。NULL の入れ物も書けない番地として扱う。
///
/// # Errors
/// 書けない番地。
///
/// # 契約
/// - 後: 入れば終わりの 0 まで書いて S_OK。足りなければ入るだけの単位と 0 を書いて (入れ物が 0 なら何も書かずに) HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。
///   大きさが 0x7FFFFFFF を超えれば 0 だけを書いて E_INVALIDARG @test(tests::a_name_is_copied_as_far_as_the_room) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwedge::the_default_host_matches_windows)
pub fn name_written(guest: &mut Guest<'_>, mut units: Vec<u16>, (out, room): (Va, Room)) -> Result<Answer, Halt> {
    let result = match copy(counted(units.len())?, room) {
        Copy::Nothing => return Ok(Answer::new(SHORT_BUFFER)),
        Copy::TooLarge => {
            units.clear();
            E_INVALIDARG
        }
        Copy::Part(count) => {
            units.truncate(usize::try_from(count).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))?);
            SHORT_BUFFER
        }
        Copy::Whole => S_OK,
    };
    units.push(0);
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    guest.write(out, &bytes)?;
    Ok(Answer::new(result))
}

/// 文字列のどちらか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// 地域の名前。
    Locale,
    /// 文字列。
    Text,
}

/// ポインタ `this` の文字列の並び。
fn texts(table: &dyn Table, this: ComObject) -> Result<&Texts, Halt> {
    table.texts(this).ok_or(Halt::Refused(DwriteCase::NotObject.into()))
}

/// `this` の `index` 番目の `part` の写し。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ扱わない使い方
/// - 後: 地域の名前か文字列の単位の並び。並びの外の番号なら `None` @test(tests::a_part_is_copied_by_its_index)
fn part(table: &dyn Table, (this, Index(index)): (ComObject, Index), part: Part) -> Result<Option<Vec<u16>>, Halt> {
    let entry = usize::try_from(index).ok().and_then(|index| texts(table, this).map(|all| all.get(index)).transpose()).transpose()?;
    Ok(entry.map(|(locale, text)| match part {
        Part::Locale => locale.encode_utf16().collect(),
        Part::Text => text.clone(),
    }))
}

/// `this` の `index` 番目の `which` の長さを `out` へ書く。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ扱わない使い方。書けない出力先なら access violation
/// - 後: 終わりの 0 を含めない単位の数を書いて S_OK。並びの外の番号なら 0xFFFFFFFF を書いて E_FAIL。最後のエラーは変えない @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
fn length(mut strings: Strings<'_>, (this, index, out): (ComObject, Index, Va), which: Part) -> Result<Answer, Halt> {
    let units = part(strings.table, (this, index), which)?;
    let (number, result) = match units {
        Some(units) => (counted(units.len())?, S_OK),
        None => (u32::MAX, E_FAIL),
    };
    strings.guest.write(out, &number.to_le_bytes())?;
    Ok(Answer::new(result))
}

/// `this` の `index` 番目の `which` を `size` 単位の入れ物 `out` へ写す。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ扱わない使い方。書けない入れ物は access violation
/// - 後: 大きさが 0 なら何も書かずに足りない失敗。並びの外の番号なら 0 だけを書いて E_FAIL。他は [`name_written`] の写し方。最後のエラーは変えない @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
fn copied(mut strings: Strings<'_>, (this, index, out, size): (ComObject, Index, Va, DataLength), which: Part) -> Result<Answer, Halt> {
    let units = part(strings.table, (this, index), which)?;
    if size.0 == 0 {
        return Ok(Answer::new(SHORT_BUFFER));
    }
    let Some(units) = units else {
        strings.guest.write(out, &[0; 2])?;
        return Ok(Answer::new(E_FAIL));
    };
    name_written(&mut strings.guest, units, (out, Room(size.0)))
}

/// IDWriteLocalizedStrings::GetCount。
///
/// # Errors
/// 文字列でないポインタ。
///
/// # 契約
/// - 後: 文字列の数 @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn get_count(strings: Strings<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(counted(texts(strings.table, this)?.len())?))
}

/// IDWriteLocalizedStrings::FindLocaleName。
///
/// # Errors
/// 文字列でないポインタ。読めない名前と書けない出力先。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに同じ地域の番号と 1、無ければ 0xFFFFFFFF と 0 を書いて S_OK。NULL の名前は 0xFFFFFFFF と 0 を書いて E_INVALIDARG。最後のエラーは変えない
///   @test(tests::a_locale_is_found_by_its_name) @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows)
pub fn find_locale_name(mut strings: Strings<'_>, (this, name, index, exists): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let all = texts(strings.table, this)?;
    strings.guest.write(index, &u32::MAX.to_le_bytes())?;
    strings.guest.write(exists, &0_u32.to_le_bytes())?;
    if name.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let name = strings.guest.wide_string(name, STRING_LIMIT)?.ok_or(Halt::Refused(DwriteCase::LongString.into()))?;
    let position = all.iter().position(|(locale, _)| alike(locale, &name));
    let number = if let Some(position) = position { counted(position)? } else { u32::MAX };
    strings.guest.write(index, &number.to_le_bytes())?;
    strings.guest.write(exists, &u32::from(position.is_some()).to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// IDWriteLocalizedStrings::GetLocaleNameLength。
///
/// # Errors
/// 文字列でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 地域の名前の長さを書いて S_OK。並びの外の番号は 0xFFFFFFFF を書いて E_FAIL @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn get_locale_name_length(strings: Strings<'_>, args: (ComObject, Index, Va)) -> Result<Answer, Halt> {
    length(strings, args, Part::Locale)
}

/// IDWriteLocalizedStrings::GetStringLength。
///
/// # Errors
/// 文字列でないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 文字列の長さを書いて S_OK。並びの外の番号は 0xFFFFFFFF を書いて E_FAIL @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn get_string_length(strings: Strings<'_>, args: (ComObject, Index, Va)) -> Result<Answer, Halt> {
    length(strings, args, Part::Text)
}

/// IDWriteLocalizedStrings::GetLocaleName。
///
/// # Errors
/// 文字列でないポインタ。書けない入れ物。
///
/// # 契約
/// - 後: 地域の名前を入れ物へ写す。足りなければ入るだけ写して HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)、並びの外の番号は E_FAIL @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn get_locale_name(strings: Strings<'_>, args: (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    copied(strings, args, Part::Locale)
}

/// IDWriteLocalizedStrings::GetString。
///
/// # Errors
/// 文字列でないポインタ。書けない入れ物。
///
/// # 契約
/// - 後: 文字列を入れ物へ写す。足りなければ入るだけ写して HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)、並びの外の番号は E_FAIL @test(tests::a_part_is_copied_by_its_index) @test(sake::guests dwfont::the_default_host_matches_windows)
pub fn get_string(strings: Strings<'_>, args: (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    copied(strings, args, Part::Text)
}

#[cfg(test)]
pub(crate) mod tests;
