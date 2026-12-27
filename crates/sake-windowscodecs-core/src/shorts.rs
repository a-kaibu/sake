//! 入れ物とメタデータの形式の短い名前と、XMP の名前空間の短い名前。
//!
//! 全て Windows 実機 (guest/wicflat.golden) で測った。名前の表は呼ぶ側が guest/wiccomponents.golden から作って渡す。
//! - 短い名前からは大文字と小文字を区別せずに探す。Windows は言葉としての比べ方 (CompareStringW) を使うので、印字できる ASCII の他の字は、
//!   見えない字 (U+00AD など) も同じ字とみなす字 (U+212A など) も答えが変わる。その字を渡せば止まる。
//! - 名前空間は一文字ずつ比べる。

use sake_num::{host_len, len32};
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, given, put, settled};
use crate::cases::WindowscodecsCase;
use crate::listed::Listed;
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 形式の GUID と短い名前の組の並び。
pub type Names = &'static [([u8; 16], &'static str)];
/// XMP の名前空間と短い名前の組の並び。
pub type Schemas = &'static [(&'static str, &'static str)];

/// 名前の変換の借りる状態。
pub struct State<'a> {
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// 形式の名前の表。
    pub names: Names,
    /// 名前空間の名前の表。
    pub schemas: Schemas,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// XMP の名前空間を知るメタデータの形式。
const SPACED: [&str; 2] = ["xmp", "xmpstruct"];

/// 名前が扱えない使い方。
fn unmeasured() -> Halt {
    Halt::Refused(WindowscodecsCase::UnmeasuredName.into())
}

/// GUID の形式の短い名前。名前の無い GUID は `PropertyNotFound`。
fn short_of(names: Names, guid: [u8; 16]) -> Result<&'static str, Refusal> {
    names.iter().find(|(known, _)| *known == guid).map(|(_, name)| *name).ok_or(Refusal::PropertyNotFound)
}

/// 0 で終わる UTF-16 の文字列。
fn units(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    guest.wide_string(at, usize::MAX)?.ok_or_else(unmeasured)
}

/// 短い名前を写す。置き場の NULL は長さだけを書き、足りない大きさは切り詰めて ERROR_INSUFFICIENT_BUFFER (長さは書かない)。
fn spell(guest: &mut Guest<'_>, name: &str, (room, buffer, count): (DataLength, Va, Va)) -> Result<(), Stop> {
    let mut text: Vec<u16> = name.encode_utf16().collect();
    let len = len32(text.len()).and_then(|len| len.checked_add(1)).ok_or_else(unmeasured)?;
    if buffer.get() != 0 {
        let most = room.0.checked_sub(1).ok_or(Refusal::InvalidArgument)?;
        text.truncate(host_len(most));
        text.push(0);
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        guest.write(buffer, &bytes)?;
        if room.0 < len {
            return Err(Refusal::ShortBuffer.into());
        }
    }
    if count.get() != 0 {
        guest.write(count, &len.to_le_bytes())?;
    }
    Ok(())
}

/// 部品の表を全て読んで終わる答え: 初めて読んだなら最後のエラーを 0 にする。
fn looked(first: bool, result: Result<(), Stop>) -> Result<Answer, Halt> {
    let answer = settled(result)?;
    Ok(if first { Answer::fail(WinError::SUCCESS, answer.value) } else { answer })
}

/// WICMapGuidToShortName。
///
/// # 契約
/// - 拒む: GUID を読めないか書けなければ access violation
/// - 後: GUID の NULL は E_INVALIDARG、名前の無い GUID は WINCODEC_ERR_PROPERTYNOTFOUND。他は名前を写した答え。名前のある GUID なら部品の表を読む @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake::guests wicflaterr::the_default_host_matches_windows) @test(sake::guests wicnameone::the_default_host_matches_windows) @test(sake_windowscodecs_core::shorts::tests::a_name_is_copied_into_its_room)
pub fn map_guid_to_short_name(mut state: State<'_>, (format, room, buffer, count): (Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let mut first = false;
    let result = (|| {
        given(format.get())?;
        let name = short_of(state.names, state.guest.read::<16>(format)?)?;
        first = state.listed.reach(Listed::Everything);
        spell(&mut state.guest, name, (room, buffer, count))
    })();
    looked(first, result)
}

/// WICMapShortNameToGuid。
///
/// # 契約
/// - 拒む: 印字できる ASCII でない字のある名前は `UnmeasuredName` で止まる。名前を読めないか書けなければ access violation
/// - 後: 名前か出力先の NULL は E_INVALIDARG、知らない名前は WINCODEC_ERR_PROPERTYNOTFOUND で出力先は触らない。大文字と小文字は区別しない @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake_windowscodecs_core::shorts::tests::a_short_name_is_found_in_any_case)
pub fn map_short_name_to_guid(mut state: State<'_>, (name, out): (Va, Va)) -> Result<Answer, Halt> {
    let mut first = false;
    let result = (|| {
        given(name.get())?;
        given(out.get())?;
        let printable = |unit: u16| u8::try_from(unit).ok().filter(|byte| (b' '..=b'~').contains(byte));
        let asked = units(&mut state.guest, name)?.into_iter().map(printable).collect::<Option<Vec<u8>>>().ok_or_else(unmeasured)?;
        first = state.listed.reach(Listed::Everything);
        let (guid, _) = state.names.iter().find(|(_, known)| known.as_bytes().eq_ignore_ascii_case(&asked)).ok_or(Refusal::PropertyNotFound)?;
        put(&mut state.guest, out, guid)
    })();
    looked(first, result)
}

/// WICMapSchemaToName。
///
/// # 契約
/// - 拒む: 引数を読めないか書けなければ access violation
/// - 後: 形式・名前空間・長さの出力先の NULL は E_INVALIDARG、XMP でない形式と知らない名前空間は WINCODEC_ERR_PROPERTYNOTFOUND。他は名前を写した答え @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake_windowscodecs_core::shorts::tests::only_xmp_formats_know_schemas)
pub fn map_schema_to_name(mut state: State<'_>, (format, space, room, buffer, count): (Va, Va, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let result = (|| {
        given(format.get())?;
        given(space.get())?;
        given(count.get())?;
        let guid = state.guest.read::<16>(format)?;
        let asked = units(&mut state.guest, space)?;
        if !short_of(state.names, guid).is_ok_and(|name| SPACED.contains(&name)) {
            return Err(Refusal::PropertyNotFound.into());
        }
        let found = state.schemas.iter().find(|(known, _)| known.encode_utf16().eq(asked.iter().copied()));
        let (_, name) = found.ok_or(Refusal::PropertyNotFound)?;
        spell(&mut state.guest, name, (room, buffer, count))
    })();
    settled(result)
}
