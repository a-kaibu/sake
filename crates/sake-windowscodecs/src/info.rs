//! 部品の情報 (IWICComponentInfo・IWICPixelFormatInfo・IWICPixelFormatInfo2) と、それを渡す IWICImagingFactory::CreateComponentInfo。
//!
//! 全て Windows 実機 (guest/wicinfo.golden) で測った。形式ごとの値は build/wic.rs がその出力から作る ([`INFOS`])。
//! - 同じ形式の情報は、何度作っても一つの物。プロセスが参照を一つ持ち続ける。
//! - IUnknown、IWICComponentInfo、IWICPixelFormatInfo と IWICPixelFormatInfo2 の三つのポインタを持つ。
//! - 画素の形式でない部品 (デコーダーやメタデータの読み手など) の情報は測っていないので、作る前に止まる。

use sake_windowscodecs_core::object::releasing;
use sake_windowscodecs_core::factory::components;
use super::objects::{Object, releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::info::{self as calls, Info};
use super::Windowscodecs;
use sake::win::api::{Dll, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake::win::ole32::com::{Interface, Slot};


include!(concat!(env!("OUT_DIR"), "/wic_table.rs"));

/// 部品の情報に共通の並び (wincodec.h の宣言の順)。
macro_rules! info_slots {
    ($($more:expr),*) => {
        &[
            Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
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

/// 名前の付いた GUID の部品。
pub(super) fn component(guid: [u8; 16]) -> components::Component {
    if info_of(guid).is_some() {
        components::Component::Format
    } else if OTHERS.contains(&guid) {
        components::Component::Other
    } else {
        components::Component::Unregistered
    }
}

/// 部品の情報を作る行が借りる状態。
pub(super) fn informing<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> components::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    let Windowscodecs { objects, infos, listed, .. } = windowscodecs;
    components::State { objects, infos, listed, component, guest: Guest::new(env, process) }
}

/// 工場を作る行が借りる状態。
pub(super) fn greeting<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> components::Greeting<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    components::Greeting { greeted: &mut windowscodecs.greeted, guest: Guest::new(env, process) }
}
