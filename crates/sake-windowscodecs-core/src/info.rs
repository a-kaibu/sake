//! IWICComponentInfo・IWICPixelFormatInfo・IWICPixelFormatInfo2 の、情報を返す方法。全て Windows 実機 (guest/wicinfo.golden) で測った。

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, given, settled};
use crate::cases::WindowscodecsCase;
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 画素の形式の部品の種類 (WICPixelFormat)。
const PIXEL_FORMAT: u32 = 0x20;
/// 署名の状態 (WICComponentSigned)。
const SIGNED: u32 = 1;
/// 作者。
const AUTHOR: &str = "Microsoft";
/// 作り手の GUID (GUID_VendorMicrosoftBuiltIn、バイトの並び)。
const VENDOR: [u8; 16] = [0xca, 0x49, 0xe7, 0xf0, 0xef, 0xed, 0x89, 0x45, 0xa7, 0x3a, 0xee, 0x0e, 0x62, 0x6a, 0x2a, 0x2b];

/// 画素の形式の情報。
#[derive(Debug)]
pub struct Info {
    /// 形式の GUID。部品の CLSID でもある。
    pub guid: [u8; 16],
    /// 名前。
    pub name: &'static str,
    /// 1 画素のビット数。
    pub bits: u32,
    /// 色の成分ごとの覆い。
    pub masks: &'static [&'static [u8]],
    /// 透明度を持てるか。
    pub clear: bool,
    /// 数の書き方 (WICPixelFormatNumericRepresentation)。
    pub numeric: u32,
    /// 色の文脈 (IWICColorContext) を持つか。
    pub profiled: bool,
}

/// 部品の情報の物を番地で引く。
pub trait Infos {
    /// 番地 `at` の情報。部品の情報でなければ `None`。
    fn info(&self, at: u32) -> Option<&'static Info>;
}

/// 情報の方法の借りる状態。
pub struct State<'a> {
    /// 部品の情報の物。
    pub infos: &'a dyn Infos,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// `this` の情報。
    fn at(&self, this: ComObject) -> Result<&'static Info, Halt> {
        self.infos.info(this.0).ok_or_else(foreign)
    }

    /// `out` が NULL でなければ `bytes` を書く。
    fn put(&mut self, out: Va, bytes: &[u8]) -> Result<(), Stop> {
        given(out.get())?;
        Ok(self.guest.write(out, bytes)?)
    }
}

/// 情報から求めた語を出力先へ書く。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は `of` の答えを書いて S_OK @test(sake_windowscodecs_core::info::tests::words_are_written)
fn told(mut state: State<'_>, this: ComObject, out: Va, of: fn(&Info) -> u32) -> Result<Answer, Halt> {
    let info = state.at(this)?;
    settled(state.put(out, &of(info).to_le_bytes()))
}

/// 情報の GUID を出力先へ書く。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は `of` の GUID を書いて S_OK @test(sake_windowscodecs_core::info::tests::words_are_written)
fn guid_told(mut state: State<'_>, this: ComObject, out: Va, of: fn(&Info) -> [u8; 16]) -> Result<Answer, Halt> {
    let info = state.at(this)?;
    settled(state.put(out, &of(info)))
}

/// 情報の文字列を写す。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: 数の出力先の NULL は E_INVALIDARG。他は終わりの 0 までの長さ (空の文字列は 0) を書く。置き場と大きさの片方だけが 0 なら E_INVALIDARG、大きさが足りなければ WINCODEC_ERR_INSUFFICIENTBUFFER、足りれば写して S_OK @test(sake_windowscodecs_core::info::tests::names_fit_or_are_refused)
fn text_told(mut state: State<'_>, (this, room, buffer, count): (ComObject, DataLength, Va, Va), of: fn(&Info) -> &'static str) -> Result<Answer, Halt> {
    let mut text: Vec<u16> = of(state.at(this)?).encode_utf16().collect();
    if !text.is_empty() {
        text.push(0);
    }
    let len = text.iter().fold(0_u32, |len, _| len.saturating_add(1));
    settled(state.put(count, &len.to_le_bytes()).and_then(|()| {
        if (room.0 == 0) != (buffer.get() == 0) {
            return Err(Refusal::InvalidArgument.into());
        }
        if room.0 == 0 {
            return Ok(());
        }
        if room.0 < len {
            return Err(Refusal::InsufficientBuffer.into());
        }
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        Ok(state.guest.write(buffer, &bytes)?)
    }))
}

/// IWICComponentInfo::GetComponentType。
///
/// # 契約
/// - 後: 画素の形式の種類を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_component_type(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |_| PIXEL_FORMAT)
}

/// IWICComponentInfo::GetCLSID と IWICPixelFormatInfo::GetFormatGUID (どちらも形式の GUID)。
///
/// # 契約
/// - 後: 形式の GUID を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_guid(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    guid_told(state, this, out, |info| info.guid)
}

/// IWICComponentInfo::GetSigningStatus。
///
/// # 契約
/// - 後: 署名済みを書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_signing_status(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |_| SIGNED)
}

/// IWICComponentInfo::GetAuthor。
///
/// # 契約
/// - 後: 作者の名前の写し @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::author_and_version_are_written)
pub fn get_author(state: State<'_>, args: (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    text_told(state, args, |_| AUTHOR)
}

/// IWICComponentInfo::GetVendorGUID。
///
/// # 契約
/// - 後: 作り手の GUID を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_vendor_guid(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    guid_told(state, this, out, |_| VENDOR)
}

/// IWICComponentInfo::GetVersion と GetSpecVersion (どちらも空の文字列)。
///
/// # 契約
/// - 後: 空の文字列の写し @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::author_and_version_are_written)
pub fn get_version(state: State<'_>, args: (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    text_told(state, args, |_| "")
}

/// IWICComponentInfo::GetFriendlyName。
///
/// # 契約
/// - 後: 形式の名前の写し @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::names_fit_or_are_refused)
pub fn get_friendly_name(state: State<'_>, args: (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    text_told(state, args, |info| info.name)
}

/// IWICPixelFormatInfo::GetColorContext。
///
/// # 契約
/// - 拒む: 色のプロファイルを持つ形式は `ColorProfile` で止まる
/// - 後: 出力先の NULL は E_INVALIDARG。他は WINCODEC_ERR_UNSUPPORTEDOPERATION @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::a_color_context_is_refused)
pub fn get_color_context(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let info = state.at(this)?;
    settled(given(out.get()).map_err(Stop::from).and_then(|()| {
        if info.profiled { Err(Halt::Refused(WindowscodecsCase::ColorProfile.into()).into()) } else { Err(Refusal::UnsupportedOperation.into()) }
    }))
}

/// IWICPixelFormatInfo::GetBitsPerPixel。
///
/// # 契約
/// - 後: ビット数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_bits_per_pixel(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |info| info.bits)
}

/// IWICPixelFormatInfo::GetChannelCount。
///
/// # 契約
/// - 後: 成分の数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_channel_count(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |info| info.masks.iter().fold(0_u32, |count, _| count.saturating_add(1)))
}

/// IWICPixelFormatInfo::GetChannelMask。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: 数の出力先の NULL と無い成分は E_INVALIDARG。他は覆いの大きさを書き、置き場があれば足りるときだけ写す @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::masks_fit_or_are_refused)
pub fn get_channel_mask(mut state: State<'_>, (this, channel, room, buffer, count): (ComObject, Index, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let mask = state.at(this)?.masks.iter().zip(0_u32..).find(|(_, number)| *number == channel.0).map(|(mask, _)| *mask);
    settled(given(count.get()).map_err(Stop::from).and_then(|()| {
        let mask = mask.ok_or(Refusal::InvalidArgument)?;
        let len = mask.iter().fold(0_u32, |len, _| len.saturating_add(1));
        state.guest.write(count, &len.to_le_bytes())?;
        if buffer.get() == 0 {
            return Ok(());
        }
        if room.0 < len {
            return Err(Refusal::InvalidArgument.into());
        }
        Ok(state.guest.write(buffer, mask)?)
    }))
}

/// IWICPixelFormatInfo2::SupportsTransparency。
///
/// # 契約
/// - 後: 透明度を持てるかを書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn supports_transparency(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |info| u32::from(info.clear))
}

/// IWICPixelFormatInfo2::GetNumericRepresentation。
///
/// # 契約
/// - 後: 数の書き方を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows) @test(sake_windowscodecs_core::info::tests::words_are_written)
pub fn get_numeric_representation(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |info| info.numeric)
}
