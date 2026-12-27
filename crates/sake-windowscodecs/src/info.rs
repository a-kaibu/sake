//! 部品の情報 (IWICComponentInfo・IWICPixelFormatInfo・IWICPixelFormatInfo2) と、それを渡す IWICImagingFactory::CreateComponentInfo。
//!
//! 全て Windows 実機 (guest/wicinfo.golden) で測った。形式ごとの値は build/wic.rs がその出力から作る ([`INFOS`])。
//! - 同じ形式の情報は、何度作っても一つの物。プロセスが参照を一つ持ち続ける。
//! - IUnknown、IWICComponentInfo、IWICPixelFormatInfo と IWICPixelFormatInfo2 の三つのポインタを持つ。
//! - 画素の形式でない部品 (デコーダーやメタデータの読み手など) の情報は測っていないので、作る前に止まる。

use super::cases::WindowscodecsCase;
use super::factory::looked_up;
use super::objects::{Halt, Object, add_ref, given, made, query_interface, read, release, retain, settled, write};
use sake_windowscodecs_core::info::{self as calls, Info};
use sake_windowscodecs_core::refusal::Refusal;
use super::{Listed, Windowscodecs};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::ole32::com::{Interface, Slot, guid};

/// IID_IWICComponentInfo。
pub(super) const IID_COMPONENT_INFO: [u8; 16] = guid(0x23BC3F0A_698B_4357_886B_F24D50671334);
/// IID_IWICPixelFormatInfo。
pub(super) const IID_FORMAT_INFO: [u8; 16] = guid(0xE8EDA601_3D48_431A_AB44_69059BE88BBE);
/// IID_IWICPixelFormatInfo2。
pub(super) const IID_FORMAT_INFO2: [u8; 16] = guid(0xA9DB33A2_AF5F_43C7_B679_74F5984B5AA4);
/// IID_IWICBitmapCodecInfo。
pub(super) const IID_CODEC_INFO: [u8; 16] = guid(0xE87A44C4_B76E_4C47_8B09_298EB12A2714);

include!(concat!(env!("OUT_DIR"), "/wic_table.rs"));

/// 部品の情報に共通の並び (wincodec.h の宣言の順)。
macro_rules! info_slots {
    ($($more:expr),*) => {
        &[
            Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetComponentType", pure(infos) calls::get_component_type)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetCLSID", pure(infos) calls::get_guid)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetSigningStatus", pure(infos) calls::get_signing_status)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetAuthor", pure(infos) calls::get_author)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetVendorGUID", pure(infos) calls::get_vendor_guid)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetVersion", pure(infos) calls::get_version)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetSpecVersion", pure(infos) calls::get_version)),
            Slot::Api(api!(Windowscodecs, "IWICComponentInfo::GetFriendlyName", pure(infos) calls::get_friendly_name)),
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
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetFormatGUID", pure(infos) calls::get_guid)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetColorContext", pure(infos) calls::get_color_context)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetBitsPerPixel", pure(infos) calls::get_bits_per_pixel)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetChannelCount", pure(infos) calls::get_channel_count)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo::GetChannelMask", pure(infos) calls::get_channel_mask)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo2::SupportsTransparency", pure(infos) calls::supports_transparency)),
        Slot::Api(api!(Windowscodecs, "IWICPixelFormatInfo2::GetNumericRepresentation", pure(infos) calls::get_numeric_representation))
    ),
};

/// GUID の画素の形式の情報。
///
/// # 契約
/// - 拒む: WIC に登録された画素の形式でなければ `None`
/// - 後: その GUID の情報 @test(sake::guests wicinfo::the_default_host_matches_windows)
pub(super) fn info_of(guid: [u8; 16]) -> Option<&'static Info> {
    INFOS.iter().find(|info| info.guid == guid)
}

/// IWICImagingFactory::CreateComponentInfo。
///
/// # 契約
/// - 拒む: 工場でない物なら `End`。画素の形式でない登録された部品は `UnmeasuredComponent` で止まる。GUID を読めないか書けなければ access violation
/// - 後: GUID か出力先の NULL は E_INVALIDARG、登録されていない GUID は WINCODEC_ERR_COMPONENTNOTFOUND で出力先は触らない。他は形式ごとに一つの情報を、参照を一つ増やして書く @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_component_info(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, clsid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    settled(shared_info(ctx, this.0, clsid, out))
}

/// [`create_component_info`] の中身。
///
/// # 契約
/// - 拒む: [`create_component_info`] の拒むもの
/// - 後: 出力先に情報のポインタ @test(sake::guests wicinfo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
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
        let addr = made(ctx, Object::Info(info.guid))?;
        ctx.dll_mut().infos.insert(guid, addr);
        addr
    };
    retain(ctx, API, addr)?;
    write(ctx, out, &addr.to_le_bytes())
}

/// 情報の方法の借りる状態。
fn infos<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { infos: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Infos for Windowscodecs {
    fn info(&self, at: u32) -> Option<&'static Info> {
        if let Some(Object::Info(guid)) = self.objects.kind_ref(at) { info_of(*guid) } else { None }
    }
}
