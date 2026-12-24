//! 入れ物とメタデータの形式の短い名前と、XMP の名前空間の短い名前。
//!
//! 全て Windows 実機 (guest/wicflat.golden) で測った。名前の表は build/wic.rs が guest/wiccomponents.golden から作る ([`NAMES`]・[`SCHEMAS`])。
//! - 短い名前からは大文字と小文字を区別せずに探す。Windows は言葉としての比べ方 (CompareStringW) を使うので、印字できる ASCII の他の字は、
//!   見えない字 (U+00AD など) も同じ字とみなす字 (U+212A など) も答えが変わる。その字を渡せば止まる。
//! - 名前空間は一文字ずつ比べる。

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::factory::looked_up;
use super::info::{NAMES, SCHEMAS};
use super::objects::{Halt, given, read, settled, write};
use super::rules::Refusal;
use super::{Listed, needs};
use crate::end::End;
use crate::guest::{Va, host_len, len32};
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::DataLength;
use crate::win::ctx::Ctx;
use crate::win::state;

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Windowscodecs, "WICMapGuidToShortName", typed map_guid_to_short_name),
    api!(Windowscodecs, "WICMapSchemaToName", typed map_schema_to_name),
    api!(Windowscodecs, "WICMapShortNameToGuid", typed map_short_name_to_guid),
];

/// XMP の名前空間を知るメタデータの形式。
const SPACED: [&str; 2] = ["xmp", "xmpstruct"];

/// GUID の形式の短い名前。
///
/// # 契約
/// - 拒む: 名前の無い GUID は `PropertyNotFound`
/// - 後: 短い名前 @test(sake::guests wicflat::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどのバイト列でも (拒む)
fn short_of(guid: [u8; 16]) -> Result<&'static str, Refusal> {
    NAMES.iter().find(|(known, _)| *known == guid).map(|(_, name)| *name).ok_or(Refusal::PropertyNotFound)
}

/// 短い名前を写す。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 置き場の NULL は長さだけを書いて S_OK。大きさ 0 は E_INVALIDARG、足りない大きさは切り詰めた名前と終わりの 0 を書いて ERROR_INSUFFICIENT_BUFFER (長さは書かない)。他は名前と長さを書いて S_OK。長さの出力先は NULL でもよい @test(sake::guests wicflat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, Va) -> Result<(), Halt>)]
fn spell(ctx: &mut Ctx<'_, '_, Windowscodecs>, name: &str, room: u32, buffer: Va, count: Va) -> Result<(), Halt> {
    let mut text: Vec<u16> = name.encode_utf16().collect();
    let len = len32(text.len()).ok_or(state("短い名前の長さ"))?.saturating_add(1);
    if buffer.get() != 0 {
        let Some(most) = room.checked_sub(1) else { return Err(Refusal::InvalidArgument.into()) };
        text.truncate(host_len(most));
        text.push(0);
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        write(ctx, buffer, &bytes)?;
        if room < len {
            return Err(Refusal::ShortBuffer.into());
        }
    }
    if count.get() == 0 { Ok(()) } else { write(ctx, count, &len.to_le_bytes()) }
}

/// WICMapGuidToShortName。
///
/// # 契約
/// - 拒む: GUID を読めないか書けなければ access violation
/// - 後: GUID の NULL は E_INVALIDARG、名前の無い GUID は WINCODEC_ERR_PROPERTYNOTFOUND。他は [`spell`] の答え。名前のある GUID なら部品の表を読む @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake::guests wicflaterr::the_default_host_matches_windows) @test(sake::guests wicnameone::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn map_guid_to_short_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (format, room, buffer, count): (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    settled(given(format).and_then(|()| {
        let guid = read::<[u8; 16]>(ctx, format)?;
        let name = short_of(guid)?;
        looked_up(ctx, Listed::Everything)?;
        spell(ctx, name, room.0, buffer, count)
    }))
}

/// WICMapShortNameToGuid。
///
/// # 契約
/// - 拒む: 印字できる ASCII でない字のある名前は `UnmeasuredName` で止まる。名前を読めないか書けなければ access violation
/// - 後: 名前か出力先の NULL は E_INVALIDARG、知らない名前は WINCODEC_ERR_PROPERTYNOTFOUND で出力先は触らない。大文字と小文字は区別しない @test(sake::guests wicflat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Va, Va)) -> Result<Reply, End>)]
fn map_short_name_to_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (name, out): (Va, Va)) -> Result<Reply, End> {
    settled(given(name).and(given(out)).and_then(|()| {
        let units = needs::units(ctx, name)?;
        let printable = |unit: u16| u8::try_from(unit).ok().filter(|byte| (b' '..=b'~').contains(byte));
        let asked = units.into_iter().map(printable).collect::<Option<Vec<u8>>>().ok_or(unsupported("WICMapShortNameToGuid", WindowscodecsCase::UnmeasuredName))?;
        looked_up(ctx, Listed::Everything)?;
        let Some((guid, _)) = NAMES.iter().find(|(_, known)| known.as_bytes().eq_ignore_ascii_case(&asked)) else { return Err(Refusal::PropertyNotFound.into()) };
        write(ctx, out, guid)
    }))
}

/// WICMapSchemaToName。
///
/// # 契約
/// - 拒む: 引数を読めないか書けなければ access violation
/// - 後: 形式・名前空間・長さの出力先の NULL は E_INVALIDARG、XMP でない形式と知らない名前空間は WINCODEC_ERR_PROPERTYNOTFOUND。他は [`spell`] の答え @test(sake::guests wicflat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Va, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn map_schema_to_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (format, space, room, buffer, count): (Va, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    settled(given(format).and(given(space)).and(given(count)).and_then(|()| {
        let guid = read::<[u8; 16]>(ctx, format)?;
        let units = needs::units(ctx, space)?;
        if !short_of(guid).is_ok_and(|name| SPACED.contains(&name)) {
            return Err(Refusal::PropertyNotFound.into());
        }
        let Some((_, name)) = SCHEMAS.iter().find(|(known, _)| known.encode_utf16().eq(units.iter().copied())) else { return Err(Refusal::PropertyNotFound.into()) };
        spell(ctx, name, room.0, buffer, count)
    }))
}
