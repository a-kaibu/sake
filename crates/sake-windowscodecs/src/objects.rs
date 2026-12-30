//! WIC の物の種類と状態、IUnknown の三つの方法、持ち合う参照。
//!
//! 全て Windows 実機 (guest/wicfactory.golden・guest/wicwrap.golden) で測った。
//! - 工場は IWICImagingFactory・IWICComponentFactory・IUnknown が一つのポインタで、IWICImagingFactory2 だけが別。他の物は IUnknown が
//!   別のポインタで、IWICBitmapSource を継ぐ物は自分のインターフェイスと IWICBitmapSource が一つのポインタ。参照の数はどのポインタから
//!   も同じ一つを数える。
//! - QueryInterface・AddRef・Release は最後のエラーを変えない。

use sake_image::Palette;

use super::bitmap;
use super::cases::WindowscodecsCase;
use super::converter;
use super::decoder;
use super::factory;
use super::frame;
use super::flow::{self, Tap};
use super::foreign;
use super::info;
use super::names;
use super::palette;
use super::reader;
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use super::scaler;
use super::stream;
use super::transform;
use super::Windowscodecs;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::step::{Carried, Keep};
use sake::win::env::abi::{self, Guest as _};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, S_OK};
use sake::win::ole32::shared::Dropped;


mod lifetime;
mod unknown;

pub(super) use unknown::{counting, creating};

pub(crate) use sake_windowscodecs_core::object::{Face, Object};
use sake_windowscodecs_core::object::faces;
pub(super) use sake_windowscodecs_core::source::Facts;
pub(super) use lifetime::{drop_reference, face_of, hand_out, made, releasing, retain, shown};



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

/// 頼みを運んだ結果。ゲストへの答えは、そこで呼び出しを終える。
///
/// # 契約
/// - 拒む: 実行を止める訳はその `End`
/// - 後: 済んだ値は続きへ、答えはそのまま返す @test(sake::guests wicstream::the_default_host_matches_windows) @test(sake::guests wicnames::the_default_host_matches_windows)
pub(super) fn carried<S, N>(result: Result<S, Halt>, keep: Keep<N>) -> Result<Carried<S, N>, End> {
    match result {
        Ok(done) => Ok(Carried::Now(done, keep)),
        Err(Halt::Answer(reply)) => Ok(Carried::Later(reply)),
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

