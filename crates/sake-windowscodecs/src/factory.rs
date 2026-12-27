//! IWICImagingFactory と IWICImagingFactory2、CoCreateInstance の作り手。
//!
//! 全て Windows 実機 (guest/wicfactory.golden・guest/wicbitmap.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 工場は呼ぶたびに新しい物を作り、二つのインターフェイスは同じ方法を持つ。
//! - 部品の表を初めて読む呼び出しだけが、最後のエラーを 0 にする: 知っている形式の CanConvert と、知らない形式を渡した呼び出しで
//!   それぞれ一度ずつ (知らない形式を先に渡せば、後の CanConvert は変えない)。

use sake_image::{Format, Rect, Size};

use super::{Listed, Windowscodecs};
use super::bitmap::{self, Bitmap, Pixels};
use super::cases::WindowscodecsCase;
use super::foreign::create;
use super::converter::Converter;
use super::decoder;
use super::file::{self, Purpose};
use super::flow::{self, Flow};
use super::format::format_of;
use super::info::{create_component_info, info_of};
use super::loads;
use super::objects::{Halt, Object, add_ref, face_of, given, hand_out, made, object, query_interface, read, read_many, release, retain, settled, write};
use sake_windowscodecs_core::buffer::{Lines, cached, wide_enough};
use sake_windowscodecs_core::lock::Locks;
use sake_windowscodecs_core::rect::{Wish, cut};
use sake_windowscodecs_core::refusal::Refusal;
use super::scaler::State;
use super::transform::{Turning, guest_source};
use super::source;
use sake::end::End;
use sake::win::error::WinError;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{AccessMask, ComObject, DataLength, EnumNumber, Pixel, Span};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

mod bitmaps;

use bitmaps::{create_bitmap, create_bitmap_from_memory, create_bitmap_from_source, create_bitmap_from_source_rect};

/// 二つの工場に共通の並び (wincodec.h の宣言の順)。
macro_rules! factory_slots {
    ($($more:literal),*) => {
        &[
            Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
            Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateDecoderFromFilename", create_decoder_from_filename)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateDecoderFromStream", create_decoder_from_stream)),
            Slot::Missing("IWICImagingFactory::CreateDecoderFromFileHandle"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateComponentInfo", create_component_info)),
            Slot::Missing("IWICImagingFactory::CreateDecoder"),
            Slot::Missing("IWICImagingFactory::CreateEncoder"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreatePalette", create_palette)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateFormatConverter", create_format_converter)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapScaler", create_bitmap_scaler)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapClipper", create_bitmap_clipper)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFlipRotator", create_bitmap_flip_rotator)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateStream", create_stream)),
            Slot::Missing("IWICImagingFactory::CreateColorContext"),
            Slot::Missing("IWICImagingFactory::CreateColorTransformer"),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmap", create_bitmap)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromSource", create_bitmap_from_source)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromSourceRect", create_bitmap_from_source_rect)),
            Slot::Api(api!(Windowscodecs, "IWICImagingFactory::CreateBitmapFromMemory", create_bitmap_from_memory)),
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
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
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
    if ctx.dll().listed >= listed {
        return Ok(());
    }
    ctx.dll_mut().listed = listed;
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

/// 工場の、引数が出力先だけの作り手。
///
/// # 契約
/// - 拒む: 工場でない物なら `End`、出力先に書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は参照 1 の `object` を書いて S_OK @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, Object) -> Result<Reply, End>)]
fn fresh(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, out: Va, object: Object) -> Result<Reply, End> {
    settled(factory(ctx, api, this).and(given(out)).and_then(|()| hand_out(ctx, object, out)))
}

/// `this` が工場であること。
///
/// # 契約
/// - 拒む: 工場でなければ `NotWicObject` で止まる
/// - 後: `this` は工場 @test(sake::guests wicfactory::the_default_host_matches_windows)
pub(super) fn factory(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    if matches!(object(ctx, api, this)?, Object::Factory) { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) }
}

/// IWICImagingFactory::CreatePalette。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 色の無いパレットを作る @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreatePalette", this.0, out, Object::Palette(sake_image::Palette::default()))
}

/// IWICImagingFactory::CreateFormatConverter。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の変換器を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_format_converter(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateFormatConverter", this.0, out, Object::Converter(Converter::New))
}

/// IWICImagingFactory::CreateBitmapScaler。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の大きさの変換を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_scaler(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapScaler", this.0, out, Object::Scaler(State::New))
}

/// IWICImagingFactory::CreateBitmapClipper。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の切り抜きを作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_clipper(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapClipper", this.0, out, Object::Clipper(None))
}

/// IWICImagingFactory::CreateBitmapFlipRotator。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の向きの変換を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_flip_rotator(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapFlipRotator", this.0, out, Object::Turner(Turning::New))
}

/// IWICImagingFactory::CreateStream。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ。流れの番号が尽きれば `Limit`
/// - 後: 初期化の前の IWICStream を作る @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateStream";
    settled(factory(ctx, API, this.0).and(given(out)).and_then(|()| {
        let number = flow::opened_flow(ctx.dll_mut(), Flow::New)?;
        hand_out(ctx, Object::Stream(number), out)
    }))
}

/// WICDecodeMetadataCacheOnLoad。
const ON_LOAD: u32 = 1;

/// IWICImagingFactory::CreateDecoderFromStream。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC と ole32 の物でない流れ、読み方を測っていないファイルなら `End`。出力先に書けなければ access violation
/// - 後: 流れか出力先の NULL は E_INVALIDARG。流れの今の位置から始まるファイルを読めれば、流れの参照を一つ持つデコーダーを書いて S_OK。読めなければ [`decoder::faulted`] の答えで、出力先と位置は変えない。作り手の好みと読む時期はどの値でも同じ @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows) @kani(wic_faults_are_failures)
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Va, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_decoder_from_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, stream, _, cache, out): (ComObject, ComObject, Va, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateDecoderFromStream";
    match factory(ctx, API, this.0).and_then(|()| decoder::from_stream(ctx, API, stream.0, out, cache.0 == ON_LOAD)) {
        Ok(reply) => Ok(reply),
        refused => settled(refused.map(|_| ())),
    }
}

/// IWICImagingFactory::CreateDecoderFromFilename。
///
/// # 契約
/// - 拒む: 工場でない物と、読むためでないアクセス、読み方を測っていないファイルなら `End`。名前を読めなければ access violation
/// - 後: 名前か出力先の NULL は E_INVALIDARG、開けないファイルは [`file::opened`] の答え。他は CreateDecoderFromStream と同じに読み、ファイルはデコーダーを離すまで開いたまま (ほかの読み手だけを許す) @test(sake::guests wicdecoder::the_default_host_matches_windows) @kani(wic_faults_are_failures)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va, AccessMask, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_decoder_from_filename(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, _, access, cache, out): (ComObject, Va, Va, AccessMask, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateDecoderFromFilename";
    match factory(ctx, API, this.0).and(given(name)).and(given(out)) {
        Ok(()) => file::opened(ctx, name, access.0, if cache.0 == ON_LOAD { Purpose::Loaded(out) } else { Purpose::Decoder(out) }),
        refused => settled(refused),
    }
}
