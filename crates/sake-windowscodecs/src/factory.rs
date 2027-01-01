//! IWICImagingFactory と IWICImagingFactory2、CoCreateInstance の作り手。
//!
//! 全て Windows 実機 (guest/wicfactory.golden・guest/wicbitmap.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 工場は呼ぶたびに新しい物を作り、二つのインターフェイスは同じ方法を持つ。
//! - 部品の表を初めて読む呼び出しだけが、最後のエラーを 0 にする: 知っている形式の CanConvert と、知らない形式を渡した呼び出しで
//!   それぞれ一度ずつ (知らない形式を先に渡せば、後の CanConvert は変えない)。

use sake_windowscodecs_core::object::releasing;
use sake_image::{Format};

use super::{Listed, Windowscodecs};
use super::cases::WindowscodecsCase;
use super::converter::Converter;
use super::flow::{self, Flow};
use super::format::format_of;
use super::info::{informing, info_of};
use sake_windowscodecs_core::factory::components;
use super::objects::{Halt, Object, face_of, made, read, releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::refusal::Refusal;
use super::transform::{Turning};
use sake::end::End;
use sake::win::error::WinError;
use sake::guest::Va;
use sake::win::api::{Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

mod supplying;
use sake_windowscodecs_core::factory::sources;
pub(crate) mod created;

use created::factories;
use sake_windowscodecs_core::factory::calls;
use sake_windowscodecs_core::encoder::calls as encoders;
use super::encoder::encoding;
use sake_windowscodecs_core::factory::bitmaps as creating;

/// 二つの工場に共通の並び (wincodec.h の宣言の順)。
macro_rules! factory_slots {
    ($($more:literal),*) => {
        &[
            Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateDecoderFromFilename", step(counting) sources::CreateDecoderFromFilename)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateDecoderFromStream", step(counting) sources::CreateDecoderFromStream)),
            Slot::Missing("IWICImagingFactory::CreateDecoderFromFileHandle"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateComponentInfo", step(informing) components::CreateComponentInfo)),
            Slot::Missing("IWICImagingFactory::CreateDecoder"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateEncoder", step(encoding) encoders::CreateEncoder)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreatePalette", step(factories) calls::CreatePalette)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateFormatConverter", step(factories) calls::CreateFormatConverter)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapScaler", step(factories) calls::CreateBitmapScaler)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapClipper", step(factories) calls::CreateBitmapClipper)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFlipRotator", step(factories) calls::CreateBitmapFlipRotator)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateStream", step(factories) calls::CreateStream)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateColorContext", step(factories) calls::CreateColorContext)),
            Slot::Missing("IWICImagingFactory::CreateColorTransformer"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmap", step(created::bitmaps) creating::CreateBitmap)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromSource", step(counting) sources::CreateBitmapFromSource)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromSourceRect", step(counting) sources::CreateBitmapFromSourceRect)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromMemory", step(created::bitmaps) creating::CreateBitmapFromMemory)),
            Slot::Missing("IWICImagingFactory::CreateBitmapFromHBITMAP"),
            Slot::Missing("IWICImagingFactory::CreateBitmapFromHICON"),
            Slot::Missing("IWICImagingFactory::CreateComponentEnumerator"),
            Slot::Missing("IWICImagingFactory::CreateFastMetadataEncoderFromDecoder"),
            Slot::Missing("IWICImagingFactory::CreateFastMetadataEncoderFromFrameDecode"),
            Slot::Missing("IWICImagingFactory::CreateQueryWriter"),
            Slot::Missing("IWICImagingFactory::CreateQueryWriterFromReader"),
            $(Slot::Missing($more),)*
        ]
    };
}

/// IWICImagingFactory。
pub static IWICIMAGINGFACTORY: Interface = Interface { module: Dll::Windowscodecs, name: "IWICImagingFactory", slots: factory_slots!() };

/// IWICImagingFactory2。
pub static IWICIMAGINGFACTORY2: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICImagingFactory2",
    slots: factory_slots!("IWICImagingFactory2::CreateImageEncoder"),
};

/// 工場でない物の IUnknown。
pub static WIC_UNKNOWN: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICUnknown",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
    ],
};

/// CoCreateInstance の作り手: 新しい工場の `iid` のポインタ。
///
/// # 契約
/// - 拒む: 工場が答えない IID なら `None` で、物は残らない。測っていない IID と、作れない COM の区画なら `End`
/// - 後: 参照 1 の新しい工場の、`iid` の面のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let made = made(ctx, Object::Factory)?;
    let face = face_of(ctx, api, made, iid)?;
    if face.is_none() {
        super::objects::drop_reference(ctx, api, made)?;
    }
    Ok(face)
}

/// 部品の表を `listed` まで読んだ: 初めてなら最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 同じところまでなら、次からは最後のエラーを変えない @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Listed) -> Result<(), End>)]
pub(super) fn looked_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, listed: Listed) -> Result<(), End> {
    if !ctx.dll_mut().listed.reach(listed) {
        return Ok(());
    }
    ctx.set_last_error(WinError::SUCCESS)
}

/// 番地の GUID の形式。
///
/// # 契約
/// - 拒む: 読めなければ access violation、登録されていて測っていない形式は `UnmeasuredFormat` で止まる
/// - 後: 登録されていない GUID は `None` @test(sake::guests wicconvert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Va) -> Result<Option<Format>, Halt>)]
pub(super) fn known_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: Va) -> Result<Option<Format>, Halt> {
    let guid = read::<[u8; 16]>(ctx, addr)?;
    let known = format_of(guid);
    if known.is_none() && info_of(guid).is_some() {
        return Err(unsupported(api, WindowscodecsCase::UnmeasuredFormat).into());
    }
    Ok(known)
}

/// 番地の GUID の形式。知らない形式は断る。
///
/// # 契約
/// - 拒む: 登録されていない GUID は `ComponentNotFound` (部品の表を引く)。ほかは [`known_at`] と同じ
/// - 後: 形式 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 部品の表を引いたことを覚える
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Va) -> Result<Format, Halt>)]
pub(super) fn format_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: Va) -> Result<Format, Halt> {
    if let Some(format) = known_at(ctx, api, addr)? {
        return Ok(format);
    }
    looked_up(ctx, Listed::Everything)?;
    Err(Refusal::ComponentNotFound.into())
}
