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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 列挙の値だけ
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 部品の表を引いたことを覚える
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, Object) -> Result<Reply, End>)]
fn fresh(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, out: Va, object: Object) -> Result<Reply, End> {
    settled(factory(ctx, api, this).and(given(out)).and_then(|()| hand_out(ctx, object, out)))
}

/// `this` が工場であること。
///
/// # 契約
/// - 拒む: 工場でなければ `NotWicObject` で止まる
/// - 後: `this` は工場 @test(sake::guests wicfactory::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn factory(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    if matches!(object(ctx, api, this)?, Object::Factory) { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject).into()) }
}

/// IWICImagingFactory::CreatePalette。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 色の無いパレットを作る @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake::guests wicpalette::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreatePalette", this.0, out, Object::Palette(sake_image::Palette::default()))
}

/// IWICImagingFactory::CreateFormatConverter。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の変換器を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_format_converter(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateFormatConverter", this.0, out, Object::Converter(Converter::New))
}

/// IWICImagingFactory::CreateBitmapScaler。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の大きさの変換を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_scaler(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapScaler", this.0, out, Object::Scaler(State::New))
}

/// IWICImagingFactory::CreateBitmapClipper。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の切り抜きを作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_clipper(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapClipper", this.0, out, Object::Clipper(None))
}

/// IWICImagingFactory::CreateBitmapFlipRotator。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ
/// - 後: 初期化の前の向きの変換を作る @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_bitmap_flip_rotator(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    fresh(ctx, "IWICImagingFactory::CreateBitmapFlipRotator", this.0, out, Object::Turner(Turning::New))
}

/// IWICImagingFactory::CreateStream。
///
/// # 契約
/// - 拒む: [`fresh`] と同じ。流れの番号が尽きれば `Limit`
/// - 後: 初期化の前の IWICStream を作る @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn create_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateStream";
    settled(factory(ctx, API, this.0).and(given(out)).and_then(|()| {
        let number = flow::opened_flow(ctx.dll_mut(), Flow::New)?;
        hand_out(ctx, Object::Stream(number), out)
    }))
}

/// IWICImagingFactory::CreateBitmap。
///
/// # 契約
/// - 拒む: 工場でない物なら `End`。形式を読めないか出力先に書けなければ access violation
/// - 後: 拒みは出力先の NULL、[`sake_windowscodecs_core::buffer::cached`]、0 の幅か高さ、知らない形式、2^32 バイト以上の画素の順で、出力先は触らない。他は 0 の画素・0 の解像度のビットマップを作り、索引の形式は色の無いパレットを持つ @test(sake::guests wicbitmap::the_default_host_matches_windows) @kani(wic_cache_options)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Span, Span, Va, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_bitmap(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, width, height, format, option, out): (ComObject, Span, Span, Va, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateBitmap";
    settled(factory(ctx, API, this.0).and(given(out)).and_then(|()| {
        let now = cached(option.0)?;
        let size = sized(width.0, height.0)?;
        let format = format_at(ctx, API, format)?;
        let held = bitmap::placed(ctx, format, size)?;
        if now {
            loads::bitmap(ctx)?;
        }
        let palette = matches!(format, Format::Index(_)).then(sake_image::Palette::default);
        hand_out(ctx, Object::Bitmap(Bitmap { size, format, resolution: [0; 4], palette, locks: Locks::Free, pixels: Pixels::Held(held) }), out)
    }))
}

/// 空でない大きさ。
///
/// # 契約
/// - 拒む: 幅か高さが 0 なら `InvalidArgument`
/// - 後: 渡した幅と高さ @test(sake::guests wicbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
const fn sized(width: u32, height: u32) -> Result<Size, Refusal> {
    if width == 0 || height == 0 { Err(Refusal::InvalidArgument) } else { Ok(Size { width, height }) }
}

/// IWICImagingFactory::CreateBitmapFromMemory。
///
/// # 契約
/// - 拒む: 工場でない物なら `End`。画素を読めないか出力先に書けなければ access violation
/// - 後: 断るときは出力先に NULL を書く。画素の NULL・0 の幅か高さ・一行に足りない行の幅は E_INVALIDARG、足りない大きさは WINCODEC_ERR_INSUFFICIENTBUFFER。他は渡した行の幅のままの写しを持つビットマップを作る (索引の形式もパレットは持たない) @test(sake::guests wicbitmap::the_default_host_matches_windows) @kani(wic_buffers_hold_the_rows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Span, Span, Va, DataLength, DataLength, Va, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_memory(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, width, height, format, stride, size, data, out): (ComObject, Span, Span, Va, DataLength, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateBitmapFromMemory";
    settled(factory(ctx, API, this.0).and(given(out)).and_then(|()| {
        write(ctx, out, &[0; 4])?;
        given(data)?;
        let picture = sized(width.0, height.0)?;
        let format = format_at(ctx, API, format)?;
        let row = format.row_bytes(width.0);
        wide_enough(row, stride.0)?;
        let lines = Lines { row, stride: stride.0, height: height.0 };
        lines.long_enough(size.0)?;
        let bytes = lines.span();
        let pixels = read_many(ctx, data, usize::try_from(bytes).map_err(|_| Refusal::ValueOverflow)?)?;
        let held = bitmap::held(ctx, stride.0, bytes)?;
        write(ctx, Va::new(held.at), &pixels)?;
        hand_out(ctx, Object::Bitmap(Bitmap { size: picture, format, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Held(held) }), out)
    }))
}

/// IWICImagingFactory::CreateBitmapFromSource。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC の物でない源なら `End`。出力先に書けなければ access violation
/// - 後: 源か出力先の NULL と 3 以上の `option` は E_INVALIDARG。0 はビットマップの源ならその物に参照を足して返し、他の源なら毎回源を読むビットマップ、1 は初めて使うときに全て写すビットマップ、2 は今写したビットマップを作る @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, option, out): (ComObject, ComObject, EnumNumber, Va)) -> Result<Reply, End> {
    // ゲストの作った源は、源に聞きながら作る。ゲストの作った源を読むビットマップは、0 の作り方ではそのまま返す。
    let itself = option.0 == 0 && matches!(ctx.dll().objects.kind_ref(under.0), Some(Object::Bitmap(_)));
    if !itself && guest_source(ctx, under.0) {
        const API: &str = "IWICImagingFactory::CreateBitmapFromSource";
        let checked = factory(ctx, API, this.0).and(given(out));
        return match checked.and_then(|()| create::start(ctx, under.0, out, create::Part::Whole(option.0))) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(from_source(ctx, this.0, under.0, option.0, out))
}

/// [`create_bitmap_from_source`] の中身。
///
/// # 契約
/// - 拒む: [`create_bitmap_from_source`] の拒むもの
/// - 後: 出力先にビットマップ @test(sake::guests wicwrap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, u32, Va) -> Result<(), Halt>)]
fn from_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, under: u32, option: u32, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICImagingFactory::CreateBitmapFromSource";
    factory(ctx, API, this)?;
    given(out)?;
    given(Va::new(under))?;
    if option > 2 {
        return Err(Refusal::InvalidArgument.into());
    }
    // ビットマップは 0 の作り方ならそのまま返す。
    if option == 0 && matches!(ctx.dll().objects.kind_ref(under), Some(Object::Bitmap(_))) {
        retain(ctx, API, under)?;
        return write(ctx, out, &under.to_le_bytes());
    }
    let facts = source::outside(ctx, API, under)?;
    if option == 2 {
        let copy = bitmap::copied(ctx, API, under, facts.size.full())?;
        return hand_out(ctx, Object::Bitmap(copy), out);
    }
    let (palette, pixels) = if option == 0 { (bitmap::carried(ctx, API, under)?, Pixels::View(under)) } else { (None, Pixels::Pending(under)) };
    retain(ctx, API, under)?;
    hand_out(ctx, Object::Bitmap(Bitmap { size: facts.size, format: facts.format, resolution: facts.resolution, palette, locks: Locks::Free, pixels }), out)
}

/// IWICImagingFactory::CreateBitmapFromSourceRect。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC の物でない源なら `End`。出力先に書けなければ access violation
/// - 後: 源か出力先の NULL は E_INVALIDARG、範囲の拒みは [`sake_windowscodecs_core::rect::cut`]。他は源に切り詰めた矩形を今写したビットマップを作る @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @kani(wic_ranges_are_cut)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Pixel, Pixel, Span, Span, Va)) -> Result<Reply, End>)]
fn create_bitmap_from_source_rect(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, x, y, width, height, out): (ComObject, ComObject, Pixel, Pixel, Span, Span, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateBitmapFromSourceRect";
    if guest_source(ctx, under.0) {
        let part = create::Part::Cut { x: x.0, y: y.0, width: width.0, height: height.0 };
        return match factory(ctx, API, this.0).and(given(out)).and_then(|()| create::start(ctx, under.0, out, part)) {
            Ok(reply) => Ok(reply),
            Err(halt) => settled(Err(halt)),
        };
    }
    settled(factory(ctx, API, this.0).and(given(out)).and(given(Va::new(under.0))).and_then(|()| {
        let whole = source::outside(ctx, API, under.0)?.size;
        let (x, width) = cut(Wish { start: x.0, count: width.0 }, whole.width)?;
        let (y, height) = cut(Wish { start: y.0, count: height.0 }, whole.height)?;
        let copy = bitmap::copied(ctx, API, under.0, Rect { x, y, size: Size { width, height } })?;
        hand_out(ctx, Object::Bitmap(copy), out)
    }))
}

/// WICDecodeMetadataCacheOnLoad。
const ON_LOAD: u32 = 1;

/// IWICImagingFactory::CreateDecoderFromStream。
///
/// # 契約
/// - 拒む: 工場でない物と、WIC と ole32 の物でない流れ、読み方を測っていないファイルなら `End`。出力先に書けなければ access violation
/// - 後: 流れか出力先の NULL は E_INVALIDARG。流れの今の位置から始まるファイルを読めれば、流れの参照を一つ持つデコーダーを書いて S_OK。読めなければ [`decoder::faulted`] の答えで、出力先と位置は変えない。作り手の好みと読む時期はどの値でも同じ @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows) @kani(wic_faults_are_failures)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va, AccessMask, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_decoder_from_filename(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, _, access, cache, out): (ComObject, Va, Va, AccessMask, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IWICImagingFactory::CreateDecoderFromFilename";
    match factory(ctx, API, this.0).and(given(name)).and(given(out)) {
        Ok(()) => file::opened(ctx, name, access.0, if cache.0 == ON_LOAD { Purpose::Loaded(out) } else { Purpose::Decoder(out) }),
        refused => settled(refused),
    }
}
