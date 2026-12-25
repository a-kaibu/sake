//! 部品の情報 (IWICComponentInfo・IWICPixelFormatInfo・IWICPixelFormatInfo2) と、それを渡す IWICImagingFactory::CreateComponentInfo。
//!
//! 全て Windows 実機 (guest/wicinfo.golden) で測った。形式ごとの値は build/wic.rs がその出力から作る ([`INFOS`])。
//! - 同じ形式の情報は、何度作っても一つの物。プロセスが参照を一つ持ち続ける。
//! - IUnknown、IWICComponentInfo、IWICPixelFormatInfo と IWICPixelFormatInfo2 の三つのポインタを持つ。
//! - 画素の形式でない部品 (デコーダーやメタデータの読み手など) の情報は測っていないので、作る前に止まる。

use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};
use super::cases::WindowscodecsCase;
use super::factory::looked_up;
use super::objects::{Halt, Object, add_ref, given, made, object, query_interface, read, release, retain, settled, write};
use sake_windowscodecs_core::refusal::Refusal;
use super::{Listed, Windowscodecs};
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, DataLength, Index};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::ole32::com::{Interface, Slot, guid};

/// IID_IWICComponentInfo。
pub(super) const IID_COMPONENT_INFO: [u8; 16] = guid(0x23BC_3F0A, 0x698B, 0x4357, [0x88, 0x6B, 0xF2, 0x4D, 0x50, 0x67, 0x13, 0x34]);
/// IID_IWICPixelFormatInfo。
pub(super) const IID_FORMAT_INFO: [u8; 16] = guid(0xE8ED_A601, 0x3D48, 0x431A, [0xAB, 0x44, 0x69, 0x05, 0x9B, 0xE8, 0x8B, 0xBE]);
/// IID_IWICPixelFormatInfo2。
pub(super) const IID_FORMAT_INFO2: [u8; 16] = guid(0xA9DB_33A2, 0xAF5F, 0x43C7, [0xB6, 0x79, 0x74, 0xF5, 0x98, 0x4B, 0x5A, 0xA4]);
/// IID_IWICBitmapCodecInfo。
pub(super) const IID_CODEC_INFO: [u8; 16] = guid(0xE87A_44C4, 0xB76E, 0x4C47, [0x8B, 0x09, 0x29, 0x8E, 0xB1, 0x2A, 0x27, 0x14]);

/// 画素の形式の部品の種類 (WICPixelFormat)。
const PIXEL_FORMAT: u32 = 0x20;
/// 署名の状態 (WICComponentSigned)。
const SIGNED: u32 = 1;
/// 作者。
const AUTHOR: &str = "Microsoft";
/// 作り手の GUID (GUID_VendorMicrosoftBuiltIn)。
const VENDOR: [u8; 16] = guid(0xF0E7_49CA, 0xEDEF, 0x4589, [0xA7, 0x3A, 0xEE, 0x0E, 0x62, 0x6A, 0x2A, 0x2B]);

/// 画素の形式の情報。
#[derive(Debug)]
pub(crate) struct Info {
    /// 形式の GUID。部品の CLSID でもある。
    guid: [u8; 16],
    /// 名前。
    name: &'static str,
    /// 1 画素のビット数。
    bits: u32,
    /// 色の成分ごとの覆い。
    masks: &'static [&'static [u8]],
    /// 透明度を持てるか。
    clear: bool,
    /// 数の書き方 (WICPixelFormatNumericRepresentation)。
    numeric: u32,
    /// 色の文脈 (IWICColorContext) を持つか。
    profiled: bool,
}

include!(concat!(env!("OUT_DIR"), "/wic_table.rs"));

/// 部品の情報に共通の並び (wincodec.h の宣言の順)。
macro_rules! info_slots {
    ($($more:expr),*) => {
        &[
            Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetComponentType", get_component_type)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetCLSID", get_component_clsid)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetSigningStatus", get_signing_status)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetAuthor", get_author)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetVendorGUID", get_vendor_guid)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetVersion", get_component_version)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetSpecVersion", get_spec_version)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetFriendlyName", get_friendly_name)),
            $($more,)*
        ]
    };
}

/// IWICComponentInfo。
pub static IWICCOMPONENTINFO: Interface = Interface { module: Dll::Windowscodecs, name: "IWICComponentInfo", slots: info_slots!() };

/// IWICPixelFormatInfo2 (IWICPixelFormatInfo も同じポインタ)。
pub static IWICPIXELFORMATINFO2: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICPixelFormatInfo2",
    slots: info_slots!(
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetFormatGUID", get_format_guid)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetColorContext", get_color_context)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetBitsPerPixel", get_bits_per_pixel)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetChannelCount", get_channel_count)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetChannelMask", get_channel_mask)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo2::SupportsTransparency", supports_transparency)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo2::GetNumericRepresentation", get_numeric_representation))
    ),
};

/// GUID の画素の形式の情報。
///
/// # 契約
/// - 拒む: WIC に登録された画素の形式でなければ `None`
/// - 後: その GUID の情報 @test(sake::guests wicinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどのバイト列でも (比べるだけ)
pub(super) fn info_of(guid: [u8; 16]) -> Option<&'static Info> {
    INFOS.iter().find(|info| info.guid == guid)
}

/// GUID で書き、読む側の表から引き直す。
impl Save for &'static Info {
    fn save(&self, out: &mut Writer) {
        self.guid.save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static Info, LoadError> {
        info_of(Save::load(input)?).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <[u8; 16]>::shape(shapes)
    }
}

/// IWICImagingFactory::CreateComponentInfo。
///
/// # 契約
/// - 拒む: 工場でない物なら `End`。画素の形式でない登録された部品は `UnmeasuredComponent` で止まる。GUID を読めないか書けなければ access violation
/// - 後: GUID か出力先の NULL は E_INVALIDARG、登録されていない GUID は WINCODEC_ERR_COMPONENTNOTFOUND で出力先は触らない。他は形式ごとに一つの情報を、参照を一つ増やして書く @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_component_info(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, clsid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    settled(shared_info(ctx, this.0, clsid, out))
}

/// [`create_component_info`] の中身。
///
/// # 契約
/// - 拒む: [`create_component_info`] の拒むもの
/// - 後: 出力先に情報のポインタ @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Va) -> Result<(), Halt>)]
fn shared_info(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, clsid: Va, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICImagingFactory::CreateComponentInfo";
    super::factory::factory(ctx, API, this)?;
    given(clsid)?;
    given(out)?;
    let guid = read::<[u8; 16]>(ctx, clsid)?;
    let Some(info) = info_of(guid) else {
        if OTHERS.contains(&guid) {
            return Err(unsupported(API, WindowscodecsCase::UnmeasuredComponent).into());
        }
        looked_up(ctx, Listed::Everything)?;
        return Err(Refusal::ComponentNotFound.into());
    };
    let known = ctx.dll().infos.get(&guid).copied();
    let addr = if let Some(addr) = known {
        addr
    } else {
        let addr = made(ctx, Object::Info(info))?;
        ctx.dll_mut().infos.insert(guid, addr);
        addr
    };
    retain(ctx, API, addr)?;
    write(ctx, out, &addr.to_le_bytes())
}

/// `this` の部品の情報。
///
/// # 契約
/// - 拒む: 部品の情報のポインタでなければ `NotWicObject` で止まる
/// - 後: 情報 @test(sake::guests wicinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn info_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'static Info, End> {
    if let Object::Info(info) = object(ctx, api, this)? { Ok(info) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// 情報から求めた語を出力先へ書く。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は `of` の答えを書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, fn(&Info) -> u32) -> Result<Reply, End>)]
fn info_told(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, out: Va, of: fn(&Info) -> u32) -> Result<Reply, End> {
    let info = info_at(ctx, api, this)?;
    settled(given(out).and_then(|()| write(ctx, out, &of(info).to_le_bytes())))
}

/// 情報の GUID を出力先へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は `guid` を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と GUID はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, [u8; 16]) -> Result<Reply, End>)]
fn info_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, out: Va, guid: [u8; 16]) -> Result<Reply, End> {
    settled(given(out).and_then(|()| write(ctx, out, &guid)))
}

/// 情報の文字列を写す。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 数の出力先の NULL は E_INVALIDARG。他は終わりの 0 までの長さ (空の文字列は 0) を書く。置き場と大きさの片方だけが 0 なら E_INVALIDARG、大きさが足りなければ WINCODEC_ERR_INSUFFICIENTBUFFER、足りれば写して S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, (u32, u32, Va, Va), fn(&Info) -> &str) -> Result<Reply, End>)]
fn info_text(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, (this, room, buffer, count): (u32, u32, Va, Va), of: fn(&Info) -> &'static str) -> Result<Reply, End> {
    let mut text: Vec<u16> = of(info_at(ctx, api, this)?).encode_utf16().collect();
    if !text.is_empty() {
        text.push(0);
    }
    let len = len32(text.len()).ok_or(state("部品の文字列の長さ"))?;
    settled(given(count).and_then(|()| {
        write(ctx, count, &len.to_le_bytes())?;
        if (room == 0) != (buffer.get() == 0) {
            return Err(Refusal::InvalidArgument.into());
        }
        if room == 0 {
            return Ok(());
        }
        if room < len {
            return Err(Refusal::InsufficientBuffer.into());
        }
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        write(ctx, buffer, &bytes)
    }))
}

/// IWICComponentInfo::GetComponentType。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は部品の種類を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_component_type(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICComponentInfo::GetComponentType", this.0, out, |_| PIXEL_FORMAT)
}

/// IWICComponentInfo::GetCLSID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 形式の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_component_clsid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICComponentInfo::GetCLSID", this.0)?;
    info_guid(ctx, out, info.guid)
}

/// IWICComponentInfo::GetSigningStatus。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は署名の状態を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_signing_status(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICComponentInfo::GetSigningStatus", this.0, out, |_| SIGNED)
}

/// IWICComponentInfo::GetAuthor。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 作者を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_author(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetAuthor", (this.0, room.0, buffer, count), |_| AUTHOR)
}

/// IWICComponentInfo::GetVendorGUID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 作り手の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_vendor_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_at(ctx, "IWICComponentInfo::GetVendorGUID", this.0)?;
    info_guid(ctx, out, VENDOR)
}

/// IWICComponentInfo::GetVersion。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 空の版を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_component_version(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetVersion", (this.0, room.0, buffer, count), |_| "")
}

/// IWICComponentInfo::GetSpecVersion。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 空の仕様の版を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_spec_version(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetSpecVersion", (this.0, room.0, buffer, count), |_| "")
}

/// IWICComponentInfo::GetFriendlyName。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 名前を [`info_text`] の決まりで写す @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_friendly_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, buffer, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    info_text(ctx, "IWICComponentInfo::GetFriendlyName", (this.0, room.0, buffer, count), |info| info.name)
}

/// IWICPixelFormatInfo::GetFormatGUID。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 形式の GUID を [`info_guid`] で書く @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_format_guid(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICPixelFormatInfo::GetFormatGUID", this.0)?;
    info_guid(ctx, out, info.guid)
}

/// IWICPixelFormatInfo::GetColorContext。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。色の文脈を持つ形式は `ColorProfile` で止まる
/// - 後: 出力先の NULL は E_INVALIDARG、色の文脈を持たない形式は WINCODEC_ERR_UNSUPPORTEDOPERATION で出力先は触らない @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_color_context(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICPixelFormatInfo::GetColorContext";
    let info = info_at(ctx, API, this.0)?;
    settled(given(out).and_then(|()| Err(if info.profiled { unsupported(API, WindowscodecsCase::ColorProfile).into() } else { Refusal::UnsupportedOperation.into() })))
}

/// IWICPixelFormatInfo::GetBitsPerPixel。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は1 画素のビット数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_bits_per_pixel(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo::GetBitsPerPixel", this.0, out, |info| info.bits)
}

/// IWICPixelFormatInfo::GetChannelCount。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は色の成分の数を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_channel_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let info = info_at(ctx, "IWICPixelFormatInfo::GetChannelCount", this.0)?;
    let count = len32(info.masks.len()).ok_or(state("画素の形式の成分の数"))?;
    settled(given(out).and_then(|()| write(ctx, out, &count.to_le_bytes())))
}

/// IWICPixelFormatInfo::GetChannelMask。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 数の出力先の NULL と、無い成分は E_INVALIDARG。他は 1 画素のバイト数を書く。置き場が NULL ならそこで S_OK、足りない大きさは E_INVALIDARG、足りれば成分の覆いを写して S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_channel_mask(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, channel, room, buffer, count): (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn supports_transparency(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo2::SupportsTransparency", this.0, out, |info| u32::from(info.clear))
}

/// IWICPixelFormatInfo2::GetNumericRepresentation。
///
/// # 契約
/// - 拒む: 部品の情報でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は数の書き方を書いて S_OK @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_numeric_representation(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    info_told(ctx, "IWICPixelFormatInfo2::GetNumericRepresentation", this.0, out, |info| info.numeric)
}
