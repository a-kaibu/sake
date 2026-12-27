//! 部品と形式の情報を返す方法。

use super::*;

/// IWICComponentInfo::GetComponentType。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は部品の種類を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_component_type(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICComponentInfo::GetComponentType", this.0, out, |_| PIXEL_FORMAT)
}

/// IWICComponentInfo::GetCLSID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 形式の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_component_clsid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICComponentInfo::GetCLSID", this.0)?;
    info_guid(ctx, out, info.guid)
}

/// IWICComponentInfo::GetSigningStatus。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は署名の状態を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_signing_status(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICComponentInfo::GetSigningStatus", this.0, out, |_| SIGNED)
}

/// IWICComponentInfo::GetAuthor。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 作者を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_author(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetAuthor", (this.0, room.0, buffer, count), |_| AUTHOR)
}

/// IWICComponentInfo::GetVendorGUID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 作り手の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_vendor_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_at(ctx, "IWICComponentInfo::GetVendorGUID", this.0)?;
    info_guid(ctx, out, VENDOR)
}

/// IWICComponentInfo::GetVersion。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 空の版を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_component_version(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetVersion", (this.0, room.0, buffer, count), |_| "")
}

/// IWICComponentInfo::GetSpecVersion。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 空の仕様の版を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_spec_version(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetSpecVersion", (this.0, room.0, buffer, count), |_| "")
}

/// IWICComponentInfo::GetFriendlyName。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 名前を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_friendly_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetFriendlyName", (this.0, room.0, buffer, count), |info| info.name)
}

/// IWICPixelFormatInfo::GetFormatGUID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 形式の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_format_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICPixelFormatInfo::GetFormatGUID", this.0)?;
    info_guid(ctx, out, info.guid)
}

/// IWICPixelFormatInfo::GetColorContext。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。色の文脈を持つ形式は `ColorProfile` で止まる
/// - 後: 出力先の NULL は E_INVALIDARG、色の文脈を持たない形式は WINCODEC_ERR_UNSUPPORTEDOPERATION で出力先は触らない @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_color_context(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICPixelFormatInfo::GetColorContext";
    let info = info_at(ctx, API, this.0)?;
    settled(given(out).and_then(|()| Err(if info.profiled { unsupported(API, WindowscodecsCase::ColorProfile).into() } else { Refusal::UnsupportedOperation.into() })))
}

/// IWICPixelFormatInfo::GetBitsPerPixel。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は1 画素のビット数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_bits_per_pixel(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo::GetBitsPerPixel", this.0, out, |info| info.bits)
}

/// IWICPixelFormatInfo::GetChannelCount。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は色の成分の数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_channel_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICPixelFormatInfo::GetChannelCount", this.0)?;
    let count = len32(info.masks.len()).ok_or(state("画素の形式の成分の数"))?;
    settled(given(out).and_then(|()| write(ctx, out, &count.to_le_bytes())))
}

/// IWICPixelFormatInfo::GetChannelMask。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 数の出力先の NULL と、無い成分は E_INVALIDARG。他は 1 画素のバイト数を書く。置き場が NULL ならそこで S_OK、足りない大きさは E_INVALIDARG、足りれば成分の覆いを写して S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_channel_mask(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, channel, room, buffer, count): (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICPixelFormatInfo::GetChannelMask", this.0)?;
    let mask = usize::try_from(channel.0).ok().and_then(|channel| info.masks.get(channel)).copied();
    settled(given(count).and_then(|()| {
        let mask = mask.ok_or(Refusal::InvalidArgument)?;
        let len = len32(mask.len()).ok_or(state("画素の形式の成分の覆い"))?;
        write(ctx, count, &len.to_le_bytes())?;
        if buffer.get() == 0 {
            return Ok(());
        }
        if room.0 < len {
            return Err(Refusal::InvalidArgument.into());
        }
        write(ctx, buffer, mask)
    }))
}

/// IWICPixelFormatInfo2::SupportsTransparency。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は透明度を持てるかを書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn supports_transparency(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo2::SupportsTransparency", this.0, out, |info| u32::from(info.clear))
}

/// IWICPixelFormatInfo2::GetNumericRepresentation。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は数の書き方を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_numeric_representation(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo2::GetNumericRepresentation", this.0, out, |info| info.numeric)
}
