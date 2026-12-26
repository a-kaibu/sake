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
use sake::win::ole32::stream::{IID_ISEQUENTIAL_STREAM, IID_ISTREAM};

/// IID の Data4 (WIC の多くのインターフェイスに共通)。
const TAIL: [u8; 8] = [0xBA, 0x0A, 0xFD, 0x2B, 0x66, 0x45, 0xFB, 0x94];
/// IID_IWICImagingFactory。
const IID_FACTORY: [u8; 16] = guid(0xEC5E_C8A9, 0xC395, 0x4314, [0x9C, 0x77, 0x54, 0xD7, 0xA9, 0x35, 0xFF, 0x70]);
/// IID_IWICImagingFactory2。
const IID_FACTORY2: [u8; 16] = guid(0x7B81_6B45, 0x1996, 0x4476, [0xB1, 0x32, 0xDE, 0x9E, 0x24, 0x7C, 0x8A, 0xF0]);
/// IID_IWICComponentFactory。
const IID_COMPONENTS: [u8; 16] = guid(0x412D_0C3A, 0x9650, 0x44FA, [0xAF, 0x5B, 0xDD, 0x2A, 0x06, 0xC8, 0xE8, 0xFB]);
/// IID_IWICBitmapDecoder。
const IID_DECODER: [u8; 16] = guid(0x9EDD_E9E7, 0x8DEE, 0x47EA, [0x99, 0xDF, 0xE6, 0xFA, 0xF2, 0xED, 0x44, 0xBF]);
/// IID_IWICPalette。
const IID_PALETTE: [u8; 16] = guid(0x0000_0040, 0xA8F2, 0x4877, TAIL);
/// IID_IWICBitmapSource。
const IID_SOURCE: [u8; 16] = guid(0x0000_0120, 0xA8F2, 0x4877, TAIL);
/// IID_IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x0000_0121, 0xA8F2, 0x4877, TAIL);
/// IID_IWICBitmapLock。
const IID_LOCK: [u8; 16] = guid(0x0000_0123, 0xA8F2, 0x4877, TAIL);
/// IID_IWICFormatConverter。
const IID_CONVERTER: [u8; 16] = guid(0x0000_0301, 0xA8F2, 0x4877, TAIL);
/// IID_IWICBitmapScaler。
const IID_SCALER: [u8; 16] = guid(0x0000_0302, 0xA8F2, 0x4877, TAIL);
/// IID_IWICBitmapClipper。
const IID_CLIPPER: [u8; 16] = guid(0xE4FB_CF03, 0x223D, 0x4E81, [0x93, 0x33, 0xD6, 0x35, 0x55, 0x6D, 0xD1, 0xB5]);
/// IID_IWICBitmapFlipRotator。
const IID_TURNER: [u8; 16] = guid(0x5009_834F, 0x2D6A, 0x41CE, [0x9E, 0x1B, 0x17, 0xC5, 0xAF, 0xF7, 0xA7, 0x82]);

/// Direct2D が絵の源に尋ねる、名前の無い三つの面の一つ目。
const IID_D2D_FIRST: [u8; 16] = guid(0xFA5B_7BEF, 0xAE88, 0x47BD, [0xBA, 0xB5, 0xF0, 0x53, 0x4C, 0x43, 0x16, 0x01]);
/// 二つ目。
const IID_D2D_SECOND: [u8; 16] = guid(0x4494_94BC, 0xB468, 0x4927, [0x96, 0xD7, 0xBA, 0x90, 0xD3, 0x1A, 0xB5, 0x05]);
/// 三つ目。
const IID_D2D_LAST: [u8; 16] = guid(0x3D4C_0C61, 0x18A4, 0x41E4, [0xBD, 0x80, 0x48, 0x1A, 0x4F, 0xC9, 0xF4, 0x64]);
/// IID_IWICStream。
const IID_WICSTREAM: [u8; 16] = guid(0x135F_F860, 0x22B7, 0x4DDF, [0xB0, 0xF6, 0x21, 0x8F, 0x4F, 0x29, 0x9A, 0x43]);

/// WIC の物のポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(crate) enum Face {
    /// IWICImagingFactory。
    #[save(1)]
    Factory,
    /// IWICImagingFactory2。
    #[save(2)]
    Factory2,
    /// 工場でない物の IUnknown。
    #[save(3)]
    Unknown,
    /// IWICPalette。
    #[save(4)]
    Palette,
    /// IWICBitmap。
    #[save(5)]
    Bitmap,
    /// IWICBitmapLock。
    #[save(6)]
    Lock,
    /// IWICFormatConverter。
    #[save(7)]
    Converter,
    /// IWICBitmapClipper。
    #[save(8)]
    Clipper,
    /// IWICBitmapFlipRotator。
    #[save(9)]
    Turner,
    /// IWICBitmapScaler。
    #[save(10)]
    Scaler,
    /// IWICStream (ISequentialStream・IStream も同じポインタ)。
    #[save(11)]
    Stream,
    /// IWICBitmapDecoder。
    #[save(12)]
    Decoder,
    /// デコーダーの、番目の絵の IWICBitmapFrameDecode (IWICBitmapSource も同じポインタ)。
    #[save(13)]
    Frame(#[save(1)] u32),
    /// デコーダーの、番目の絵の IUnknown。
    #[save(14)]
    FrameUnknown(#[save(1)] u32),
    /// IWICMetadataQueryReader。
    #[save(15)]
    Reader,
    /// メタデータの名前の IEnumString。
    #[save(16)]
    Names,
    /// IWICComponentInfo。
    #[save(17)]
    Info,
    /// 画素の形式の IWICPixelFormatInfo と IWICPixelFormatInfo2。
    #[save(18)]
    FormatInfo,
}

/// WIC の物の種類と状態。
#[derive(Debug, Save)]
pub(crate) enum Object {
    /// 工場。
    #[save(1)]
    Factory,
    /// パレット。
    #[save(2)]
    Palette(#[save(1)] Palette),
    /// ビットマップ。
    #[save(3)]
    Bitmap(#[save(1)] Bitmap),
    /// ビットマップの据え付け。
    #[save(4)]
    Lock(#[save(1)] Lock),
    /// 画素の形式の変換器。
    #[save(5)]
    Converter(#[save(1)] Converter),
    /// 切り抜き。
    #[save(6)]
    Clipper(#[save(1)] Option<Clipper>),
    /// 向きの変換。
    #[save(7)]
    Turner(#[save(1)] Turning),
    /// 大きさの変換。
    #[save(8)]
    Scaler(#[save(1)] State),
    /// 流れ (番号)。
    #[save(9)]
    Stream(#[save(1)] u32),
    /// 絵のファイルのデコーダーと、その絵。
    #[save(10)]
    Decoder(#[save(1)] Box<Decoding>),
    /// メタデータの読み手。
    #[save(11)]
    Reader(#[save(1)] MetaReader),
    /// メタデータの名前の並び。
    #[save(12)]
    Names(#[save(1)] Listing),
    /// 画素の形式の情報。
    #[save(13)]
    Info(#[save(1)] &'static Info),
    /// ゲストの作った源の上の切り抜き。
    #[save(14)]
    GuestClipper(#[save(1)] Clipper),
    /// ゲストの作った源の上の向きの変換。
    #[save(15)]
    GuestTurner(#[save(1)] foreign::Turner),
    /// ゲストの作った源の上の大きさの変換。
    #[save(16)]
    GuestScaler(#[save(1)] foreign::scale::Scaled),
    /// ゲストの作った源の上の、まだ写していないビットマップ。
    #[save(17)]
    GuestBitmap(#[save(1)] foreign::lazy::Lazy),
    /// ゲストの作った源の、向きを変えた写しの上の向きの変換。
    #[save(18)]
    GuestDirect(#[save(1)] foreign::direct::Direct),
    /// ゲストの作った源の写しのインターフェイスに任せた大きさの変換。
    #[save(19)]
    GuestDirectScaler(#[save(1)] foreign::direct::Direct),
}

impl Object {
    /// 物を作ったときに渡すポインタの種類。
    ///
    /// # 契約
    /// - 後: 物の種類ごとの面 @kani(wic_faces_answer_themselves)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub(super) const fn face(&self) -> Face {
        match self {
            Object::Factory => Face::Factory,
            Object::Palette(_) => Face::Palette,
            Object::Bitmap(_) | Object::GuestBitmap(_) => Face::Bitmap,
            Object::Lock(_) => Face::Lock,
            Object::Converter(_) => Face::Converter,
            Object::Clipper(_) | Object::GuestClipper(_) => Face::Clipper,
            Object::Turner(_) | Object::GuestTurner(_) | Object::GuestDirect(_) => Face::Turner,
            Object::Scaler(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) => Face::Scaler,
            Object::Stream(_) => Face::Stream,
            Object::Decoder(_) => Face::Decoder,
            Object::Reader(_) => Face::Reader,
            Object::Names(_) => Face::Names,
            Object::Info(_) => Face::Info,
        }
    }

    /// 絵の源としての種類。
    ///
    /// # 契約
    /// - 後: ビットマップ、切り抜きと JPEG でない絵の他は `Filter` (絵の源でない物は源にならない) @test(sake::guests wicscaler::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub(super) fn kind(&self) -> Kind {
        match self {
            Object::Bitmap(_) | Object::GuestBitmap(_) => Kind::Bitmap,
            Object::Clipper(_) => Kind::Clipper,
            Object::Decoder(decoding) => {
                if decoding.file.container == Container::Jpeg {
                    Kind::Filter
                } else {
                    Kind::Clipper
                }
            }
            Object::Factory | Object::Palette(_) | Object::Lock(_) | Object::Converter(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) => Kind::Filter,
        }
    }

    /// 物が持つ、ほかの WIC の物への参照 (数だけ並ぶ)。
    ///
    /// # 契約
    /// - 後: 物を消すときに減らすポインタ @test(sake::guests wicedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    fn holds(&self) -> Vec<u32> {
        match self {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す ([`release`])。
            Object::Factory | Object::Palette(_) | Object::Stream(_) | Object::Decoder(_) | Object::Info(_) | Object::Scaler(State::New | State::Refused(_)) | Object::Clipper(None) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => Vec::new(),
            Object::Bitmap(bitmap) => bitmap.holds(),
            Object::Lock(lock) => vec![lock.bitmap()],
            Object::Converter(converter) => converter.holds(),
            Object::Clipper(Some(clipper)) => vec![clipper.source],
            Object::Turner(turning) => turning.holds(),
            Object::Scaler(State::Ready(scaling)) => scaling.holds(),
            Object::Reader(reader) => vec![reader.source.owner],
            Object::Names(listing) => if listing.copied { Vec::new() } else { vec![listing.source.owner] },
        }
    }
}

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
///
/// 篩型で絞らない: 結果はどの値でも (写すだけ)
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
///
/// 篩型で絞らない: 結果はどれでも (写すだけ)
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
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn given(addr: Va) -> Result<(), Halt> {
    if addr.get() == 0 { Err(Refusal::InvalidArgument.into()) } else { Ok(()) }
}

/// ゲストから値を読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗は `End`
/// - 後: `addr` の値 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
pub(super) fn read<T: sake::win::env::abi::Layout>(ctx: &mut Ctx<'_, '_, Windowscodecs>, addr: Va) -> Result<T, Halt> {
    ctx.read_or_raise::<T>(addr)?.map_err(Halt::Answer)
}

/// ゲストから `len` バイトを読む。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗は `End`
/// - 後: `addr` からのバイト列 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (読めなければ拒む)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とバイト列はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8]) -> Result<(), Halt>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Windowscodecs>, addr: Va, bytes: &[u8]) -> Result<(), Halt> {
    ctx.write_or_raise(addr, bytes)?.map_err(Halt::Answer)
}

/// `this` の物。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 物の種類と状態を貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn object<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Object, End> {
    ctx.dll().objects.kind_ref(this).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))
}

/// `this` の物を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 物の種類と状態を貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Object, End>)]
pub(super) fn object_mut<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Object, End> {
    ctx.dll_mut().objects.kind_mut(this).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 引数の IWICPalette の中身。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの写し @test(sake::guests wicpalette::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn palette_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<Palette, Halt> {
    given(Va::new(addr))?;
    if let Object::Palette(palette) = object(ctx, api, addr)? { Ok(palette.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) }
}

/// 引数の IWICPalette の中身を `palette` にする。
///
/// # 契約
/// - 拒む: パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの中身は `palette` @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Palette) -> Result<(), Halt>)]
pub(super) fn set_palette_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32, palette: Palette) -> Result<(), Halt> {
    let Object::Palette(held) = object_mut(ctx, api, addr)? else { return Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) };
    *held = palette;
    Ok(())
}

/// 面の仮想関数の表。
///
/// # 契約
/// - 後: 面ごとの表 @test(sake::guests wicfactory::the_default_host_matches_windows)
const fn interface(face: Face) -> &'static Interface {
    match face {
        Face::Factory => &factory::IWICIMAGINGFACTORY,
        Face::Factory2 => &factory::IWICIMAGINGFACTORY2,
        Face::Unknown | Face::FrameUnknown(_) => &factory::WIC_UNKNOWN,
        Face::Palette => &palette::IWICPALETTE,
        Face::Bitmap => &bitmap::IWICBITMAP,
        Face::Lock => &bitmap::IWICBITMAPLOCK,
        Face::Converter => &converter::IWICFORMATCONVERTER,
        Face::Clipper => &transform::IWICBITMAPCLIPPER,
        Face::Turner => &transform::IWICBITMAPFLIPROTATOR,
        Face::Scaler => &scaler::IWICBITMAPSCALER,
        Face::Stream => &stream::IWICSTREAM,
        Face::Decoder => &decoder::IWICBITMAPDECODER,
        Face::Frame(_) => &frame::IWICBITMAPFRAMEDECODE,
        Face::Reader => &reader::IWICMETADATAQUERYREADER,
        Face::Names => &names::IENUMSTRING,
        Face::Info => &info::IWICCOMPONENTINFO,
        Face::FormatInfo => &info::IWICPIXELFORMATINFO2,
    }
}

/// 作ったときの面が `main` の物が、IID `iid` に答える面。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface`
/// - 後: 答える面。答えないと測った IID は `None` @kani(wic_faces_answer_themselves) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
fn wanted(main: Face, iid: [u8; 16]) -> Result<Option<Face>, WindowscodecsCase> {
    let asked = match iid {
        IID_IUNKNOWN => {
            if let Face::Frame(number) = main {
                return Ok(Some(Face::FrameUnknown(number)));
            }
            // 工場と名前の並びは IUnknown も同じポインタ。
            return Ok(Some(if matches!(main, Face::Factory | Face::Names) { main } else { Face::Unknown }));
        }
        IID_COMPONENTS | IID_FACTORY => Face::Factory,
        IID_FACTORY2 => return Ok(if matches!(main, Face::Factory) { Some(Face::Factory2) } else { None }),
        IID_SOURCE => {
            return Ok(match main {
                Face::Bitmap | Face::Converter | Face::Clipper | Face::Turner | Face::Scaler | Face::Frame(_) => Some(main),
                Face::Factory | Face::Factory2 | Face::Unknown | Face::Palette | Face::Lock | Face::Stream | Face::Decoder | Face::FrameUnknown(_) | Face::Reader | Face::Names | Face::Info | Face::FormatInfo => None,
            });
        }
        IID_PALETTE => Face::Palette,
        IID_BITMAP => Face::Bitmap,
        IID_LOCK => Face::Lock,
        IID_CONVERTER => Face::Converter,
        IID_SCALER => Face::Scaler,
        IID_CLIPPER => Face::Clipper,
        IID_TURNER => Face::Turner,
        IID_DECODER => Face::Decoder,
        IID_READER => Face::Reader,
        IID_STRINGS => Face::Names,
        IID_FRAME => return Ok(if matches!(main, Face::Frame(_)) { Some(main) } else { None }),
        // 部品の情報でない物は、どれもこの四つを尋ねて測っていない。
        IID_COMPONENT_INFO | IID_FORMAT_INFO | IID_FORMAT_INFO2 | IID_CODEC_INFO if !matches!(main, Face::Info) => return Err(WindowscodecsCase::UnmeasuredInterface),
        IID_COMPONENT_INFO => Face::Info,
        IID_FORMAT_INFO | IID_FORMAT_INFO2 => return Ok(Some(Face::FormatInfo)),
        IID_CODEC_INFO => return Ok(None),
        IID_WICSTREAM | IID_ISTREAM | IID_ISEQUENTIAL_STREAM => Face::Stream,
        // Direct2D の CreateBitmapFromWicBitmap が尋ねる面。絵の源はどれも答えない (guest/d2dwic.golden)。
        IID_D2D_FIRST | IID_D2D_SECOND | IID_D2D_LAST if matches!(main, Face::Bitmap | Face::Converter | Face::Scaler | Face::Clipper | Face::Turner) => return Ok(None),
        _ => return Err(WindowscodecsCase::UnmeasuredInterface),
    };
    Ok(if main == asked { Some(main) } else { None })
}

/// 新しい物を参照 1 で作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`
/// - 後: 物を作ったときの面のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 物はどれでも (表に載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Object) -> Result<u32, End>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: Object) -> Result<u32, End> {
    let face = object.face();
    let addr = ctx.com_object(interface(face))?;
    ctx.dll_mut().objects.insert(face, addr, object);
    Ok(addr)
}

/// `this` の物の `iid` の面のポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: 測っていない IID と、WIC の物でないポインタなら `End`
/// - 後: 面ごとに決まった一つのポインタ。答えない IID は `None` @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn face_of(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let object = object(ctx, api, this)?;
    // 絵のポインタに尋ねれば、絵の面が答える。
    let main = match ctx.dll().objects.face_at(this) {
        Some(Face::Frame(number) | Face::FrameUnknown(number)) => Face::Frame(number),
        _ => object.face(),
    };
    if let Object::Decoder(decoding) = object
        && decoding.denies(main != Face::Decoder, iid).map_err(|case| unsupported(api, case))?
    {
        return Ok(None);
    }
    let Some(face) = wanted(main, iid).map_err(|case| unsupported(api, case))? else { return Ok(None) };
    shown(ctx, this, face).map(Some)
}

/// `this` の物の面 `face` のポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`
/// - 後: 面ごとに決まった一つのポインタ @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Face) -> Result<u32, End>)]
pub(super) fn shown(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, face: Face) -> Result<u32, End> {
    if let Some(addr) = ctx.dll().objects.face(this, face) {
        return Ok(addr);
    }
    let addr = ctx.com_object(interface(face))?;
    ctx.dll_mut().objects.add_face(ComObject(this), face, addr)?;
    Ok(addr)
}

/// 参照を一つ増やす。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる。数があふれれば `Limit`
/// - 後: 増やした後の数 @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<u32, End> {
    ctx.dll_mut().objects.add_ref(addr, unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 参照を一つ減らし、最後なら物を消して、持っていた参照も順に減らす。
///
/// # 契約
/// - 拒む: WIC の物のポインタでなければ `NotWicObject` で止まる
/// - 後: 減らした後の数。0 になった物のブロックと区画は空き、据え付けは書き戻して外す @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<u32, End>)]
pub(super) fn drop_reference(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<u32, End> {
    dropped(ctx, api, addr).map(|(left, _)| left)
}

/// [`drop_reference`] と、消えたデコーダーの持つゲームの流れ (呼んだ側が Release する)。
///
/// # 契約
/// - 拒む: [`drop_reference`] と同じ
/// - 後: 減らした後の数と、消えたデコーダーの流れ @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(u32, Vec<u32>), End>)]
fn dropped(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<(u32, Vec<u32>), End> {
    let mut streams = Vec::new();
    let mut left = None;
    let mut dropping = vec![addr];
    // 物は作った順にだけ互いを指すので、たどる先は必ず尽きる。
    while let Some(next) = dropping.pop() {
        let (dropped, object) = ctx.dll_mut().objects.release_kind(next).ok_or(unsupported(api, WindowscodecsCase::NotWicObject))?;
        let count = match dropped {
            Dropped::Left(count) => count,
            Dropped::Last(faces) => {
                for face in faces {
                    ctx.free_com_object(face)?;
                }
                0
            }
        };
        left = left.or(Some(count));
        if let Some(object) = object {
            dropping.extend(object.holds());
            match object {
                Object::Bitmap(bitmap) => bitmap::discard(ctx, &bitmap)?,
                Object::Lock(lock) => bitmap::unlock(ctx, api, &lock)?,
                Object::Stream(number) => dropping.extend(flow::loosen(ctx, api, Tap::Inner(number))?),
                Object::Decoder(decoding) => {
                    if let Tap::Guest(stream) = decoding.tap {
                        streams.push(stream);
                    }
                    dropping.extend(decoder::discard(ctx, api, &decoding)?);
                }
                Object::Factory | Object::Palette(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::GuestClipper(_) | Object::GuestTurner(_) | Object::GuestDirect(_) | Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::GuestBitmap(_) => {}
            }
        }
    }
    left.map(|left| (left, streams)).ok_or_else(|| unsupported(api, WindowscodecsCase::NotWicObject))
}

/// 作った物のポインタを、確かめた出力先へ書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 出力先に新しい物のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Object, Va) -> Result<(), Halt>)]
pub(super) fn hand_out(ctx: &mut Ctx<'_, '_, Windowscodecs>, object: Object, out: Va) -> Result<(), Halt> {
    let addr = made(ctx, object)?;
    write(ctx, out, &addr.to_le_bytes())
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: WIC の物でないポインタと、測っていない IID なら `End`。読めないか書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。答える IID なら面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    settled(queried(ctx, this.0, iid, out))
}

/// [`query_interface`] の中身。
///
/// # 契約
/// - 拒む: [`query_interface`] の拒むもの
/// - 後: 出力先にポインタを書いた @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Va) -> Result<(), Halt>)]
fn queried(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, iid: Va, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICUnknown::QueryInterface";
    given(out)?;
    let iid = read::<[u8; 16]>(ctx, iid)?;
    let addr = face_of(ctx, API, this, iid)?;
    write(ctx, out, &addr.absent(Absent::NotFound, 0).to_le_bytes())?;
    if addr.is_none() {
        return Err(Refusal::NoInterface.into());
    }
    retain(ctx, API, this)?;
    Ok(())
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: WIC の物でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    retain(ctx, "IWICUnknown::AddRef", this.0).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: WIC の物でないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら物を消し、ゲストの作った源を持っていればその Release を呼ぶ @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    let held = ctx.dll().objects.kind_ref(this.0).into_iter().flat_map(foreign::held).collect::<Vec<_>>();
    let (left, streams) = dropped(ctx, "IWICUnknown::Release", this.0)?;
    // 消えた物がゲストの作った源かゲームの流れを持っていれば、持つ数だけ Release を呼んでから数を返す。
    let mut released = if left == 0 { held } else { Vec::new() };
    released.extend(streams);
    if !released.is_empty() {
        return series::methods(ctx, released.into_iter().map(Method::release).collect(), left);
    }
    Ok(Reply::Return(left))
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
