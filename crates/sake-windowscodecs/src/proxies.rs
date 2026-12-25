//! COM のメソッドを呼ぶだけの関数 (`IWIC…_Proxy`)。C から WIC を使うための入口。
//!
//! 全て Windows 実機 (guest/wicproxy.golden) で測った。`this` と、要る引数が 0 でないかを見て、`this` の表のメソッドを同じ引数で呼び、その答えを
//! そのまま返す。最後のエラーは触らない。`this` はゲストが自分で作った物でもよい。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use super::Windowscodecs;
use super::objects::{Halt, read, write};
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::api::{Api, api};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::args::Passed;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::{Reply, state};

/// 関数の表。型の引数は、呼ぶメソッドの表の番号、0 を拒む引数 (下の位から)、引数の数。
pub static APIS: [Api; 100] = [
    api!(Windowscodecs, "IPropertyBag2_Write_Proxy", passed_on::<4, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapClipper_Initialize_Proxy", passed_on::<8, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_DoesSupportAnimation_Proxy", passed_on::<18, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_DoesSupportLossless_Proxy", passed_on::<20, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_DoesSupportMultiframe_Proxy", passed_on::<21, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_GetContainerFormat_Proxy", passed_on::<11, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_GetDeviceManufacturer_Proxy", passed_on::<14, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_GetDeviceModels_Proxy", passed_on::<15, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_GetFileExtensions_Proxy", passed_on::<17, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapCodecInfo_GetMimeTypes_Proxy", passed_on::<16, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapDecoder_CopyPalette_Proxy", passed_on::<7, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetColorContexts_Proxy", passed_on::<10, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetDecoderInfo_Proxy", passed_on::<6, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetFrameCount_Proxy", passed_on::<12, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetFrame_Proxy", passed_on::<13, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetMetadataQueryReader_Proxy", passed_on::<8, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetPreview_Proxy", passed_on::<9, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapDecoder_GetThumbnail_Proxy", passed_on::<11, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapEncoder_Commit_Proxy", passed_on::<11, 0b1, 1>),
    api!(Windowscodecs, "IWICBitmapEncoder_CreateNewFrame_Proxy", passed_on::<10, 0b11, 3>),
    api!(Windowscodecs, "IWICBitmapEncoder_GetEncoderInfo_Proxy", passed_on::<5, 0b11, 2>),
    api!(Windowscodecs, "IWICBitmapEncoder_GetMetadataQueryWriter_Proxy", passed_on::<12, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapEncoder_Initialize_Proxy", passed_on::<3, 0b11, 3>),
    api!(Windowscodecs, "IWICBitmapEncoder_SetPalette_Proxy", passed_on::<7, 0b11, 2>),
    api!(Windowscodecs, "IWICBitmapEncoder_SetThumbnail_Proxy", passed_on::<8, 0b11, 2>),
    api!(Windowscodecs, "IWICBitmapFlipRotator_Initialize_Proxy", passed_on::<8, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmapFrameDecode_GetColorContexts_Proxy", passed_on::<9, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmapFrameDecode_GetMetadataQueryReader_Proxy", passed_on::<8, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapFrameDecode_GetThumbnail_Proxy", passed_on::<10, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_Commit_Proxy", passed_on::<12, 0b1, 1>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_GetMetadataQueryWriter_Proxy", passed_on::<13, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_Initialize_Proxy", passed_on::<3, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_SetColorContexts_Proxy", passed_on::<7, 0b101, 3>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_SetResolution_Proxy", set_resolution),
    api!(Windowscodecs, "IWICBitmapFrameEncode_SetSize_Proxy", passed_on::<4, 0b111, 3>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_SetThumbnail_Proxy", passed_on::<9, 0b11, 2>),
    api!(Windowscodecs, "IWICBitmapFrameEncode_WriteSource_Proxy", write_source),
    api!(Windowscodecs, "IWICBitmapLock_GetDataPointer_STA_Proxy", passed_on::<5, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmapLock_GetStride_Proxy", passed_on::<4, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapScaler_Initialize_Proxy", passed_on::<8, 0b1, 5>),
    api!(Windowscodecs, "IWICBitmapSource_CopyPalette_Proxy", passed_on::<6, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapSource_CopyPixels_Proxy", passed_on::<7, 0b1, 5>),
    api!(Windowscodecs, "IWICBitmapSource_GetPixelFormat_Proxy", passed_on::<4, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmapSource_GetResolution_Proxy", passed_on::<5, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmapSource_GetSize_Proxy", passed_on::<3, 0b1, 3>),
    api!(Windowscodecs, "IWICBitmap_Lock_Proxy", passed_on::<8, 0b1, 4>),
    api!(Windowscodecs, "IWICBitmap_SetPalette_Proxy", passed_on::<9, 0b1, 2>),
    api!(Windowscodecs, "IWICBitmap_SetResolution_Proxy", passed_on::<10, 0b1, 5>),
    api!(Windowscodecs, "IWICColorContext_InitializeFromMemory_Proxy", passed_on::<4, 0b1, 3>),
    api!(Windowscodecs, "IWICComponentFactory_CreateMetadataWriterFromReader_Proxy", passed_on::<31, 0b1, 4>),
    api!(Windowscodecs, "IWICComponentFactory_CreateQueryWriterFromBlockWriter_Proxy", passed_on::<33, 0b1, 3>),
    api!(Windowscodecs, "IWICComponentInfo_GetAuthor_Proxy", passed_on::<6, 0b1, 4>),
    api!(Windowscodecs, "IWICComponentInfo_GetCLSID_Proxy", passed_on::<4, 0b1, 2>),
    api!(Windowscodecs, "IWICComponentInfo_GetFriendlyName_Proxy", passed_on::<10, 0b1, 4>),
    api!(Windowscodecs, "IWICComponentInfo_GetSpecVersion_Proxy", passed_on::<9, 0b1, 4>),
    api!(Windowscodecs, "IWICComponentInfo_GetVersion_Proxy", passed_on::<8, 0b1, 4>),
    api!(Windowscodecs, "IWICFastMetadataEncoder_Commit_Proxy", passed_on::<3, 0b1, 1>),
    api!(Windowscodecs, "IWICFastMetadataEncoder_GetMetadataQueryWriter_Proxy", passed_on::<4, 0b1, 2>),
    api!(Windowscodecs, "IWICFormatConverter_Initialize_Proxy", passed_on::<8, 0b1, 8>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapClipper_Proxy", passed_on::<12, 0b11, 2>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapFlipRotator_Proxy", passed_on::<13, 0b11, 2>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapFromHBITMAP_Proxy", passed_on::<21, 0b1, 5>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapFromHICON_Proxy", passed_on::<22, 0b1, 3>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapFromMemory_Proxy", passed_on::<20, 0b1, 8>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapFromSource_Proxy", passed_on::<18, 0b1, 4>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmapScaler_Proxy", passed_on::<11, 0b11, 2>),
    api!(Windowscodecs, "IWICImagingFactory_CreateBitmap_Proxy", passed_on::<17, 0b1, 6>),
    api!(Windowscodecs, "IWICImagingFactory_CreateComponentInfo_Proxy", passed_on::<6, 0b101, 3>),
    api!(Windowscodecs, "IWICImagingFactory_CreateDecoderFromFileHandle_Proxy", passed_on::<5, 0b10001, 5>),
    api!(Windowscodecs, "IWICImagingFactory_CreateDecoderFromFilename_Proxy", passed_on::<3, 0b10_0011, 6>),
    api!(Windowscodecs, "IWICImagingFactory_CreateDecoderFromStream_Proxy", passed_on::<4, 0b10011, 5>),
    api!(Windowscodecs, "IWICImagingFactory_CreateEncoder_Proxy", passed_on::<8, 0b1011, 4>),
    api!(Windowscodecs, "IWICImagingFactory_CreateFastMetadataEncoderFromDecoder_Proxy", passed_on::<24, 0b1, 3>),
    api!(Windowscodecs, "IWICImagingFactory_CreateFastMetadataEncoderFromFrameDecode_Proxy", passed_on::<25, 0b1, 3>),
    api!(Windowscodecs, "IWICImagingFactory_CreateFormatConverter_Proxy", passed_on::<10, 0b11, 2>),
    api!(Windowscodecs, "IWICImagingFactory_CreatePalette_Proxy", passed_on::<9, 0b11, 2>),
    api!(Windowscodecs, "IWICImagingFactory_CreateQueryWriterFromReader_Proxy", passed_on::<27, 0b1, 4>),
    api!(Windowscodecs, "IWICImagingFactory_CreateQueryWriter_Proxy", passed_on::<26, 0b1, 4>),
    api!(Windowscodecs, "IWICImagingFactory_CreateStream_Proxy", passed_on::<14, 0b11, 2>),
    api!(Windowscodecs, "IWICMetadataBlockReader_GetCount_Proxy", passed_on::<4, 0b1, 2>),
    api!(Windowscodecs, "IWICMetadataBlockReader_GetReaderByIndex_Proxy", passed_on::<5, 0b1, 3>),
    api!(Windowscodecs, "IWICMetadataQueryReader_GetContainerFormat_Proxy", passed_on::<3, 0b1, 2>),
    api!(Windowscodecs, "IWICMetadataQueryReader_GetEnumerator_Proxy", passed_on::<6, 0b1, 2>),
    api!(Windowscodecs, "IWICMetadataQueryReader_GetLocation_Proxy", passed_on::<4, 0b1, 4>),
    api!(Windowscodecs, "IWICMetadataQueryReader_GetMetadataByName_Proxy", passed_on::<5, 0b1, 3>),
    api!(Windowscodecs, "IWICMetadataQueryWriter_RemoveMetadataByName_Proxy", passed_on::<8, 0b1, 2>),
    api!(Windowscodecs, "IWICMetadataQueryWriter_SetMetadataByName_Proxy", passed_on::<7, 0b1, 3>),
    api!(Windowscodecs, "IWICPalette_GetColorCount_Proxy", get_color_count),
    api!(Windowscodecs, "IWICPalette_GetColors_Proxy", passed_on::<9, 0b1, 4>),
    api!(Windowscodecs, "IWICPalette_GetType_Proxy", passed_on::<7, 0b1, 2>),
    api!(Windowscodecs, "IWICPalette_HasAlpha_Proxy", passed_on::<12, 0b1, 2>),
    api!(Windowscodecs, "IWICPalette_InitializeCustom_Proxy", passed_on::<4, 0b1, 3>),
    api!(Windowscodecs, "IWICPalette_InitializeFromBitmap_Proxy", passed_on::<5, 0b1, 4>),
    api!(Windowscodecs, "IWICPalette_InitializeFromPalette_Proxy", passed_on::<6, 0b1, 2>),
    api!(Windowscodecs, "IWICPalette_InitializePredefined_Proxy", passed_on::<3, 0b1, 3>),
    api!(Windowscodecs, "IWICPixelFormatInfo_GetBitsPerPixel_Proxy", passed_on::<13, 0b1, 2>),
    api!(Windowscodecs, "IWICPixelFormatInfo_GetChannelCount_Proxy", passed_on::<14, 0b1, 2>),
    api!(Windowscodecs, "IWICPixelFormatInfo_GetChannelMask_Proxy", passed_on::<15, 0b1, 5>),
    api!(Windowscodecs, "IWICStream_InitializeFromIStream_Proxy", passed_on::<14, 0b1, 2>),
    api!(Windowscodecs, "IWICStream_InitializeFromMemory_Proxy", passed_on::<16, 0b1, 3>),
];

/// IWICBitmapFrameEncode::SetResolution の番号。
const SET_RESOLUTION: usize = 5;
/// IWICBitmapFrameEncode::WriteSource の番号。
const WRITE_SOURCE: usize = 11;
/// IWICPalette::GetColorCount の番号。
const GET_COLOR_COUNT: usize = 8;
/// 通る最小の解像度。
const FINEST: f64 = f64::EPSILON;

/// メソッドの番号 `SLOT` を同じ引数で呼ぶ関数。
///
/// # 契約
/// - 拒む: `NEEDED` の位の引数が 0 なら E_INVALIDARG。`this` の表を読めなければ access violation
/// - 後: メソッドの答え @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, [Passed; N]) -> Result<Reply, End>)]
fn passed_on<const SLOT: usize, const NEEDED: u32, const N: usize>(ctx: &mut Ctx<'_, '_, Windowscodecs>, args: [Passed; N]) -> Result<Reply, End> {
    let args = args.map(|Passed(word)| word);
    if !supplied(&args, NEEDED) {
        return Ok(refused());
    }
    called(ctx, SLOT, args.into_iter().map(Arg::Value).collect(), Then::Result)
}

/// IWICBitmapFrameEncode_SetResolution_Proxy。
///
/// # 契約
/// - 拒む: `this` の NULL と、[`fine`] でない解像度は E_INVALIDARG。`this` の表を読めなければ access violation
/// - 後: メソッドの答え @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, [Passed; 5]) -> Result<Reply, End>)]
fn set_resolution(ctx: &mut Ctx<'_, '_, Windowscodecs>, args: [Passed; 5]) -> Result<Reply, End> {
    let args = args.map(|Passed(word)| word);
    let [this, x, x_high, y, y_high] = args;
    if this == 0 || !fine(x, x_high) || !fine(y, y_high) {
        return Ok(refused());
    }
    called(ctx, SET_RESOLUTION, args.into_iter().map(Arg::Value).collect(), Then::Result)
}

/// IWICBitmapFrameEncode_WriteSource_Proxy。
///
/// # 契約
/// - 拒む: `this` と源の NULL、左上が負の矩形は E_INVALIDARG。矩形か `this` の表を読めなければ access violation
/// - 後: メソッドの答え。空の矩形は NULL にして渡す @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形と表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
fn write_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, source, rect): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    if this.0 == 0 || source.0 == 0 {
        return Ok(refused());
    }
    let mut passed = 0;
    if rect.get() != 0 {
        match read::<[u32; 4]>(ctx, rect) {
            Ok(edges) => match drawable(edges.map(u32::cast_signed)) {
                Some(true) => passed = rect.get(),
                Some(false) => {}
                None => return Ok(refused()),
            },
            Err(Halt::Answer(reply)) => return Ok(reply),
            Err(Halt::End(end)) => return Err(end),
        }
    }
    called(ctx, WRITE_SOURCE, vec![Arg::Value(this.0), Arg::Value(source.0), Arg::Value(passed)], Then::Result)
}

/// IWICPalette_GetColorCount_Proxy。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG。`this` の表を読めなければ access violation
/// - 後: メソッドに自分の場所 (初めは 0) を渡し、続きは [`counted`] @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_color_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    if this.0 == 0 || out.get() == 0 {
        return Ok(refused());
    }
    match method(ctx, GET_COLOR_COUNT, this.0)? {
        Ok(target) => Ok(leaf::call(ctx, target, vec![Arg::Value(this.0), Arg::Block(vec![0; 4])], &super::Next::Counting(Counting { out }))),
        Err(reply) => Ok(reply),
    }
}

/// 色の数を数えているメソッドが戻った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Counting {
    /// 色の数の出力先。
    #[save(1)]
    out: Va,
}

impl Counting {
    /// 色の数を `out` へ書く続き。
    pub(super) const fn new(out: Va) -> Self {
        Counting { out }
    }

    /// 色の数の出力先。
    pub(super) const fn out(self) -> Va {
        self.out
    }
}

/// IWICPalette_GetColorCount_Proxy の、メソッドが戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: `out` に書けなければ access violation
/// - 後: メソッドの成否に関わらず、場所の値を `out` へ書いて、メソッドの答えを返す @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの答えはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Counting, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn counted(ctx: &mut Ctx<'_, '_, Windowscodecs>, Counting { out }: Counting, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let count = contents.first().ok_or(state("GetColorCount に渡した場所"))?;
    match write(ctx, out, count) {
        Ok(()) => Ok(Reply::Return(result)),
        Err(Halt::Answer(reply)) => Ok(reply),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 引数の始めの物の、`slot` 番目のメソッドを呼ぶ。
///
/// # 契約
/// - 前: 始めの引数は 0 でない値 @caller
/// - 拒む: 表を読めなければ access violation
/// - 後: 今の表のメソッドを引数のまま呼び、続きは `then` @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, usize, Vec<Arg>, Then) -> Result<Reply, End>)]
fn called(ctx: &mut Ctx<'_, '_, Windowscodecs>, slot: usize, args: Vec<Arg>, then: Then) -> Result<Reply, End> {
    let Some(Arg::Value(this)) = args.first() else { return Err(state("メソッドの引数の物")) };
    match method(ctx, slot, *this)? {
        Ok(target) => Ok(Reply::Call(Callback { target, args, then })),
        Err(reply) => Ok(reply),
    }
}

/// 物 `this` の、`slot` 番目のメソッドの番地。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation の答え
/// - 後: 今の表の `slot` 番目 @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番号はどの値でも (表から読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, usize, u32) -> Result<Result<u32, Reply>, End>)]
fn method(ctx: &mut Ctx<'_, '_, Windowscodecs>, slot: usize, this: u32) -> Result<Result<u32, Reply>, End> {
    let offset = len32(slot).ok_or(state("メソッドの番号"))?.wrapping_mul(4);
    let [table] = match ctx.read_or_raise::<[u32; 1]>(Va::new(this))? {
        Ok(table) => table,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(ctx.read_or_raise::<[u32; 1]>(Va::new(table.wrapping_add(offset)))?.map(|[target]| target))
}

/// 引数を断る答え。
///
/// # 契約
/// - 後: E_INVALIDARG @test(sake::guests wicproxy::the_default_host_matches_windows)
const fn refused() -> Reply {
    Reply::Return(code(Refusal::InvalidArgument))
}

/// `needed` の位の番目の引数が、どれも 0 でないか。
///
/// # 契約
/// - 後: 位の立つ番目の引数が全て 0 でないときだけ真 @kani(wic_proxies_need_their_arguments) @test(sake::guests wicproxy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも
fn supplied(args: &[u32], needed: u32) -> bool {
    let mut left = needed;
    for &arg in args {
        if left & 1 == 1 && arg == 0 {
            return false;
        }
        left = left.wrapping_shr(1);
    }
    true
}

/// 二つの語の解像度が、通る大きさか。
///
/// # 契約
/// - 後: 通る最小の数以上なら真、非数は偽 @kani(wic_resolutions_are_positive) @test(sake::guests wicproxy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
fn fine(low: u32, high: u32) -> bool {
    f64::from_bits(u64::from(high).wrapping_shl(32) | u64::from(low)) >= FINEST
}

/// 絵を書く矩形 (左・上・幅・高さ) に、画素があるか。
///
/// # 契約
/// - 拒む: 左か上が負なら `None` @kani(wic_rectangles_start_inside) @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 後: 幅と高さが正のときだけ真 @kani(wic_rectangles_start_inside)
///
/// 篩型で絞らない: 矩形はどの値でも (拒む)
const fn drawable(rect: [i32; 4]) -> Option<bool> {
    let [x, y, width, height] = rect;
    if x < 0 || y < 0 { None } else { Some(width > 0 && height > 0) }
}
