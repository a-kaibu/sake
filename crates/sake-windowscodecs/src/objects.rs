//! WIC の物の種類と状態、IUnknown の三つの方法、持ち合う参照。
//!
//! 全て Windows 実機 (guest/wicfactory.golden・guest/wicwrap.golden) で測った。
//! - 工場は IWICImagingFactory・IWICComponentFactory・IUnknown が一つのポインタで、IWICImagingFactory2 だけが別。他の物は IUnknown が
//!   別のポインタで、IWICBitmapSource を継ぐ物は自分のインターフェイスと IWICBitmapSource が一つのポインタ。参照の数はどのポインタから
//!   も同じ一つを数える。
//! - QueryInterface・AddRef・Release は最後のエラーを変えない。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_image::{Container, Format, Palette, Size};

use super::bitmap::{self, Bitmap, Lock};
use super::cases::WindowscodecsCase;
use super::converter::{self, Converter};
use super::decoder::{self, Decoding, IID_FRAME};
use super::factory;
use super::frame;
use super::flow::{self, Tap};
use super::foreign;
use super::info::{self, IID_CODEC_INFO, IID_COMPONENT_INFO, IID_FORMAT_INFO, IID_FORMAT_INFO2, Info};
use super::names::{self, IID_STRINGS, Listing};
use super::palette;
use super::reader::{self, IID_READER, MetaReader};
use super::hresult::code;
use sake_windowscodecs_core::holds::Kind;
use sake_windowscodecs_core::refusal::Refusal;
use super::scaler::{self, State};
use super::stream;
use super::transform::{self, Clipper, Turning};
use super::Windowscodecs;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest as _};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, guid};
use sake::win::ole32::shared::Dropped;
use sake::win::series::{self, Method};
use sake_ole32::stream::{IID_ISEQUENTIAL_STREAM, IID_ISTREAM};

#[cfg(kani)]
use lifetime::wanted;

mod shapes;
mod lifetime;

pub(crate) use shapes::{Face, Object};
pub(super) use lifetime::{add_ref, drop_reference, face_of, hand_out, made, query_interface, release, retain, shown};

/// IID_IWICImagingFactory。
const IID_FACTORY: [u8; 16] = guid(0xEC5EC8A9_C395_4314_9C77_54D7A935FF70);
/// IID_IWICImagingFactory2。
const IID_FACTORY2: [u8; 16] = guid(0x7B816B45_1996_4476_B132_DE9E247C8AF0);
/// IID_IWICComponentFactory。
const IID_COMPONENTS: [u8; 16] = guid(0x412D0C3A_9650_44FA_AF5B_DD2A06C8E8FB);
/// IID_IWICBitmapDecoder。
const IID_DECODER: [u8; 16] = guid(0x9EDDE9E7_8DEE_47EA_99DF_E6FAF2ED44BF);
/// IID_IWICPalette。
const IID_PALETTE: [u8; 16] = guid(0x00000040_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapSource。
const IID_SOURCE: [u8; 16] = guid(0x00000120_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x00000121_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapLock。
const IID_LOCK: [u8; 16] = guid(0x00000123_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICFormatConverter。
const IID_CONVERTER: [u8; 16] = guid(0x00000301_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapScaler。
const IID_SCALER: [u8; 16] = guid(0x00000302_A8F2_4877_BA0A_FD2B6645FB94);
/// IID_IWICBitmapClipper。
const IID_CLIPPER: [u8; 16] = guid(0xE4FBCF03_223D_4E81_9333_D635556DD1B5);
/// IID_IWICBitmapFlipRotator。
const IID_TURNER: [u8; 16] = guid(0x5009834F_2D6A_41CE_9E1B_17C5AFF7A782);

/// Direct2D が絵の源に尋ねる、名前の無い三つの面の一つ目。
const IID_D2D_FIRST: [u8; 16] = guid(0xFA5B7BEF_AE88_47BD_BAB5_F0534C431601);
/// 二つ目。
const IID_D2D_SECOND: [u8; 16] = guid(0x449494BC_B468_4927_96D7_BA90D31AB505);
/// 三つ目。
const IID_D2D_LAST: [u8; 16] = guid(0x3D4C0C61_18A4_41E4_BD80_481A4FC9F464);
/// IID_IWICStream。
const IID_WICSTREAM: [u8; 16] = guid(0x135FF860_22B7_4DDF_B0F6_218F4F299A43);

/// 処理を途中で終える訳。
#[derive(Debug)]
pub(super) enum Halt {
    /// ゲストへの答え (失敗の HRESULT か、access violation)。
    Answer(Reply),
    /// 実行を止める。
    End(End),
}

impl From<End> for Halt {
    fn from(end: End) -> Halt {
        Halt::End(end)
    }
}

impl From<Refusal> for Halt {
    fn from(refusal: Refusal) -> Halt {
        Halt::Answer(Reply::Return(code(refusal)))
    }
}

/// 方法の結果を返す答えにする (答えを持つ結果)。
///
/// # 契約
/// - 後: 拒みの答えはそのまま返し、実行を止める訳は `End` @test(sake::guests wiclazy::the_default_host_matches_windows)
pub(super) fn replied(result: Result<Reply, Halt>) -> Result<Reply, End> {
    match result {
        Ok(reply) | Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 処理の結果を答えにする。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: 終わりまで進めば S_OK、途中の答えはその答え @test(sake::guests wicbitmap::the_default_host_matches_windows)
pub(super) fn settled(result: Result<(), Halt>) -> Result<Reply, End> {
    match result {
        Ok(()) => Ok(Reply::Return(S_OK)),
        Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 出力先か入力のポインタが NULL でないこと。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG
/// - 後: `addr` は NULL でない @test(sake::guests wicbitmap::the_default_host_matches_windows)
pub(super) fn given(addr: Va) -> Result<(), Halt> {
    if addr.get() == 0 { Err(Refusal::InvalidArgument.into()) } else { Ok(()) }
}

/// ゲストから値を読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗は `End`
/// - 後: `addr` の値 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
pub(super) fn read<T: sake::win::env::abi::Layout>(ctx: &mut Ctx<'_, '_, Windowscodecs>, addr: Va) -> Result<T, Halt> {
    ctx.read_or_raise::<T>(addr)?.map_err(Halt::Answer)
}

/// ゲストから `len` バイトを読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗は `End`
/// - 後: `addr` からのバイト列 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, usize) -> Result<Vec<u8>, Halt>)]
pub(super) fn read_many(ctx: &mut Ctx<'_, '_, Windowscodecs>, addr: Va, len: usize) -> Result<Vec<u8>, Halt> {
    let (process, at) = (ctx.process(), ctx.at());
    abi::read_vec(process, ctx.env(), addr, len).or_raise(at)?.map_err(Halt::Answer)
}

/// ゲストへ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え、kome の失敗は `End`
/// - 後: `addr` へ `bytes` を書いた @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8]) -> Result<(), Halt>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Windowscodecs>, addr: Va, bytes: &[u8]) -> Result<(), Halt> {
    ctx.write_or_raise(addr, bytes)?.map_err(Halt::Answer)
}

/// `this` の物。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 物の種類と状態を貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
pub(super) fn object<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Object, End> {
    ctx.dll().objects.kind_ref(this).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))
}

/// `this` の物を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 物の種類と状態を貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Object, End>)]
pub(super) fn object_mut<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Object, End> {
    ctx.dll_mut().objects.kind_mut(this).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 引数の IWICPalette の中身。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの写し @test(sake::guests wicpalette::the_default_host_matches_windows)
pub(super) fn palette_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<Palette, Halt> {
    given(Va::new(addr))?;
    if let Object::Palette(palette) = object(ctx, api, addr)? { Ok(palette.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) }
}

/// 引数の IWICPalette の中身を `palette` にする。
///
/// # 契約
/// - 拒む: パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの中身は `palette` @test(sake::guests wicpalette::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Palette) -> Result<(), Halt>)]
pub(super) fn set_palette_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32, palette: Palette) -> Result<(), Halt> {
    let Object::Palette(held) = object_mut(ctx, api, addr)? else { return Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) };
    *held = palette;
    Ok(())
}

/// 絵の源の、画素を読まずに分かること。
#[derive(Clone, Debug)]
pub(super) struct Facts {
    /// 大きさ。
    pub size: Size,
    /// 画素の形式。
    pub format: Format,
    /// 横と縦の解像度 (double の小さい桁の語から)。
    pub resolution: [u32; 4],
}

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 17] = [
    &super::bitmap::IWICBITMAP,
    &super::bitmap::IWICBITMAPLOCK,
    &super::transform::IWICBITMAPCLIPPER,
    &super::transform::IWICBITMAPFLIPROTATOR,
    &super::palette::IWICPALETTE,
    &super::info::IWICCOMPONENTINFO,
    &super::info::IWICPIXELFORMATINFO2,
    &super::reader::IWICMETADATAQUERYREADER,
    &super::decoder::IWICBITMAPDECODER,
    &super::factory::IWICIMAGINGFACTORY,
    &super::factory::IWICIMAGINGFACTORY2,
    &super::factory::WIC_UNKNOWN,
    &super::converter::IWICFORMATCONVERTER,
    &super::names::IENUMSTRING,
    &super::scaler::IWICBITMAPSCALER,
    &super::frame::IWICBITMAPFRAMEDECODE,
    &super::stream::IWICSTREAM,
];

#[cfg(kani)]
mod proofs;
