//! 装置のビットマップを作る関数 (gdi32 の `CreateBitmap`・`CreateBitmapIndirect`・`CreateCompatibleBitmap`・
//! `CreateDiscardableBitmap`・`CreateDIBitmap`)。
//!
//! 全て Windows 実機 (guest/bmpmake.golden・guest/dibmono.golden・guest/gdifault.golden) で測った。
//! - 幅か高さが 0 なら、他の符号によらず標準のオブジェクトの 1x1 の白黒のビットマップを返す。
//! - 白黒 (1 ビット) と画面と同じ 32 ビットのビットマップを作る。32 ビットの画素は上の 8 ビットまで残る。
//! - `CreateDIBitmap` は見出しの大きさのビットマップを DC と互換の形で作り、CBM_INIT なら DIB の画素で埋める。白黒へは、
//!   色表のある DIB なら色表の白に最も近い番号だけ、他なら真っ白だけが白になる。

use kome::Resource;

use super::api::{BI_BITFIELDS, DIB_RGB_COLORS, header_word};
use super::device::{apply_mono_bits, apply_screen_bits, mono_stride};
use super::packed::{self, Header};
use super::{Bitmap, Device, Format, Gdi, Hgdi, Object, Spare, Surface, device};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

/// 装置のビットマップを作る関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "CreateBitmap", create_bitmap),
    api!(Gdi32, "CreateBitmapIndirect", create_bitmap_indirect),
    api!(Gdi32, "CreateCompatibleBitmap", create_compatible_bitmap),
    api!(Gdi32, "CreateDiscardableBitmap", create_discardable_bitmap),
    api!(Gdi32, "CreateDIBitmap", create_di_bitmap),
];

/// 装置のビットマップの画素の数の上限 (4096 × 4096)。
const MAX_PIXELS: u32 = 1 << 24;
/// BITMAP の長さ。
const BITMAP_LEN: usize = 24;
/// BITMAP の bmBitsPixel の位置 (Windows が最初に読む欄)。
const BITS_PIXEL: u32 = 18;
/// CBM_INIT。
const CBM_INIT: u32 = 4;
/// 色の表の使い方の、知らない値の始め (DIB_PAL_INDICES の 2 の次)。
const UNKNOWN_USAGE: u32 = 3;
/// BITMAPINFOHEADER の長さと、BI_BITFIELDS のマスクまでの長さ。
const INFO: usize = 40;
const INFO_MASKS: usize = 52;

/// 頼まれた大きさの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    /// 標準の 1x1 のビットマップ。
    Stock,
    /// 作れない大きさ。
    Negative,
    /// 幅と高さ。
    Made(u32, u32),
}

/// 幅と高さの引数の読み方。
///
/// # 契約
/// - 後: どちらかが 0 なら `Stock`、どちらかが負なら `Negative`、他は幅と高さ @kani(gdi_bitmap_size) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はどの値でも (証明 gdi_bitmap_size が全ての値を確かめる)
#[flux_rs::spec(fn(u32, u32) -> Size)]
const fn extent(width: u32, height: u32) -> Size {
    if width == 0 || height == 0 {
        Size::Stock
    } else if width.cast_signed() < 0 || height.cast_signed() < 0 {
        Size::Negative
    } else {
        Size::Made(width, height)
    }
}

/// planes `planes`・ビット数 `bits` のビットマップの形式。
///
/// # 契約
/// - 拒む: 測っていない組 (planes が 2 以上か、ビット数が 0・1・32 でない) なら `Err`
/// - 後: planes とビット数がどちらも 1 以下なら白黒、1 と 32 なら 32 ビット、0 と 32 は作れず `None` @kani(gdi_bitmap_format) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 引数はどの値でも (証明 gdi_bitmap_format が全ての値を確かめる)
#[flux_rs::spec(fn(u32, u32) -> Result<Option<Format>, Gdi32Case>)]
const fn format_of(planes: u32, bits: u32) -> Result<Option<Format>, Gdi32Case> {
    match (planes, bits) {
        (0 | 1, 0 | 1) => Ok(Some(Format::Mono)),
        (1, 32) => Ok(Some(Format::Screen)),
        (0, 32) => Ok(None),
        _ => Err(Gdi32Case::OtherBitmapDepth),
    }
}

/// 形式 `format` の、行の画素に要るバイト数 (16 ビットへ揃えた長さ)。
///
/// # 契約
/// - 後: 白黒は 16 ビットへ揃えたビットの長さ、32 ビットは幅の 4 倍 (あふれは飽和)
/// - 変える: なし
///
/// 篩型で絞らない: 幅はどの値でも (あふれは飽和)
#[flux_rs::spec(fn(Format, u32) -> u32)]
const fn row_bytes(format: Format, width: u32) -> u32 {
    match format {
        Format::Mono => mono_stride(width),
        Format::Screen => width.saturating_mul(4),
    }
}

/// 装置のビットマップを登録してハンドルを返す。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ハンドルの返り値
/// - 変える: ctx
/// - 失敗: 何も変えない
fn insert(ctx: &mut Ctx<'_, '_, Gdi>, bitmap: Device) -> Result<Reply, End> {
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(bitmap), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 全ての画素が 0 の装置のビットマップ。
///
/// # 契約
/// - 拒む: 画素が多すぎれば `Unsupported`
/// - 後: 幅 × 高さの、上の 8 ビットまで 0 の画素
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさはどの値でも (多すぎれば断る)
#[flux_rs::spec(fn(&str, Format, u32, u32) -> Result<Device, End>)]
fn blank(api: &'static str, format: Format, width: u32, height: u32) -> Result<Device, End> {
    let count = width.saturating_mul(height);
    if count > MAX_PIXELS {
        return Err(unsupported(api, Gdi32Case::TooManyPixels));
    }
    Ok(Device { width, height, format, pixels: vec![device::BLACK; host_len(count)], spare: Spare::Zero })
}

/// `data` の、行が `stride` バイトの画素で埋めたビットマップを作る。
///
/// # 契約
/// - 前: `stride` は [`row_bytes`] 以上
/// - 拒む: [`blank`] の拒む大きさ、読めない画素なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 上の行からの画素 (`data` が NULL なら全て 0) のビットマップのハンドル。白黒は上のビットから、1 が白 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Format, u32, u32), (u32, u32)) -> Result<Reply, End>)]
fn from_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (format, width, height): (Format, u32, u32), (data, stride): (u32, u32)) -> Result<Reply, End> {
    let mut made = blank(api, format, width, height)?;
    if data != 0 {
        let used = host_len(row_bytes(format, width));
        let whole = host_len(stride.saturating_mul(height));
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(data), whole).or_unsupported(api, Gdi32Case::UnreadablePixels)?;
        let mut rows = Vec::with_capacity(used.saturating_mul(host_len(height)));
        for row in bytes.chunks(host_len(stride).max(1)) {
            rows.extend_from_slice(row.get(..used).ok_or(state("行の画素"))?);
        }
        match format {
            Format::Mono => apply_mono_bits(&mut made, &rows),
            Format::Screen => apply_screen_bits(&mut made, &rows),
        }
    }
    insert(ctx, made)
}

/// # 契約
/// - 前: `data` が 0 でなければ、16 ビットへ揃えた行の画素がゲストのメモリにある
/// - 拒む: [`format_of`] の拒む形、0 のビット数に画素、画素が多すぎる、読めなければ `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 幅か高さが 0 なら標準の 1x1 のビットマップ。負なら ERROR_INVALID_PARAMETER で NULL。他は白黒か 32 ビットのビットマップを作りハンドルを返す (32 ビットで planes が 0 なら NULL)。画素は `data` のもの、NULL なら 0。最後のエラーは変えない @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests devbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, (width, height, planes, bits, data): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateBitmap";
    let (width, height) = match extent(width, height) {
        Size::Stock => return Ok(Reply::Return(ctx.dll().default_bitmap().0)),
        Size::Negative => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Size::Made(width, height) => (width, height),
    };
    if bits == 0 && data != 0 {
        return Err(unsupported(API, Gdi32Case::OtherBitmapDepth));
    }
    match format_of(planes, bits).map_err(|case| unsupported(API, case))? {
        Some(format) => from_rows(ctx, API, (format, width, height), (data, row_bytes(format, width))),
        None => Ok(Reply::Return(0)),
    }
}

/// BITMAP の行の幅 `stride` を受けるか。
///
/// # 契約
/// - 後: 0 でない偶数で、幅 `width` の `bits` ビットの画素に足りれば真 @kani(gdi_bitmap_stride) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 語はどの値でも (証明 gdi_bitmap_stride が確かめる)
#[flux_rs::spec(fn(u32, u32, u32) -> bool)]
fn whole_rows(stride: u32, width: u32, bits: u32) -> bool {
    stride != 0 && stride.is_multiple_of(2) && u64::from(width).saturating_mul(u64::from(bits)) <= u64::from(stride).saturating_mul(8)
}

/// # 契約
/// - 拒む: [`format_of`] の拒む形、0 のビット数に NULL の画素、画素が多すぎる、読めない画素なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 読めない BITMAP は bmBitsPixel の番地の access violation。行の幅が [`whole_rows`] でないか planes が 0 か大きさが負なら ERROR_INVALID_PARAMETER で NULL。幅か高さが 0 なら標準の 1x1 のビットマップ。ビット数 0 は最後のエラーを変えずに NULL。他は bmWidthBytes ごとの行の画素のビットマップ。型は見ない @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — BITMAP と画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_bitmap_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CreateBitmapIndirect";
    let bits = match ctx.read_or_raise::<[u8; 2]>(Va::new(bitmap.wrapping_add(BITS_PIXEL)))? {
        Ok(bits) => u32::from(u16::from_le_bytes(bits)),
        Err(raised) => return Ok(raised),
    };
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(bitmap), BITMAP_LEN).or_unsupported(API, Gdi32Case::UnreadablePixels)?;
    let word = |at: usize| header_word(&bytes, at);
    let (width, height, stride, planes, data) = (word(4), word(8), word(12), word(16) & 0xFFFF, word(20));
    let size = extent(width, height);
    if planes == 0 || size == Size::Negative || !whole_rows(stride, width, bits) {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let Size::Made(width, height) = size else {
        return Ok(Reply::Return(ctx.dll().default_bitmap().0));
    };
    if bits == 0 {
        return if data == 0 { Err(unsupported(API, Gdi32Case::OtherBitmapDepth)) } else { Ok(Reply::Return(0)) };
    }
    match format_of(planes, bits).map_err(|case| unsupported(API, case))? {
        Some(format) => from_rows(ctx, API, (format, width, height), (data, stride)),
        None => Ok(Reply::Return(0)),
    }
}

/// DC `dc` と互換のビットマップの形式。
///
/// # 契約
/// - 拒む: DIB セクションを選んだ DC (Windows では DIB セクションになる) なら `Unsupported`
/// - 後: 画面とウィンドウと、32 ビットの装置のビットマップを選んだ DC は 32 ビット、既定のビットマップと白黒のビットマップを選んだ DC は白黒、DC でなければ `None` @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn compatible(gdi: &Gdi, api: &'static str, dc: Hgdi) -> Result<Option<Format>, End> {
    let Some(surface) = gdi.dc_ref(dc).map(|dc| dc.surface) else { return Ok(None) };
    let bitmap = match surface {
        Surface::Screen | Surface::Window(_) => return Ok(Some(Format::Screen)),
        Surface::Bitmap(bitmap) => bitmap,
    };
    match gdi.bitmap(bitmap) {
        Some(Bitmap::Device(device)) => Ok(Some(device.format)),
        Some(Bitmap::Artwork(_)) => Ok(Some(Format::Screen)),
        Some(Bitmap::Dib(_)) => Err(unsupported(api, Gdi32Case::CompatibleBitmapOfDibDc)),
        Some(Bitmap::Default) | None => Ok(Some(Format::Mono)),
    }
}

/// CreateCompatibleBitmap と CreateDiscardableBitmap。
///
/// # 契約
/// - 拒む: DIB セクションを選んだメモリ DC、画素が多すぎれば `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: DC でなければ NULL。幅か高さが 0 なら標準の 1x1 のビットマップ。負なら NULL。他は [`compatible`] の形式の、全ての画素が 0 のビットマップを作り、ハンドルを返す。最後のエラーは変えない @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (u32, u32, u32)) -> Result<Reply, End>)]
fn compatible_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, width, height): (u32, u32, u32)) -> Result<Reply, End> {
    let Some(format) = compatible(ctx.dll(), api, Hgdi(dc))? else { return Ok(Reply::Return(0)) };
    match extent(width, height) {
        Size::Stock => Ok(Reply::Return(ctx.dll().default_bitmap().0)),
        Size::Negative => Ok(Reply::Return(0)),
        Size::Made(width, height) => {
            let made = blank(api, format, width, height)?;
            insert(ctx, made)
        }
    }
}

/// # 契約
/// - 拒む: [`compatible_bitmap`] の拒むもの
/// - 後: DC と互換のビットマップ ([`compatible_bitmap`]) @test(sake::guests devbitmap::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_compatible_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32)) -> Result<Reply, End> {
    compatible_bitmap(ctx, "CreateCompatibleBitmap", args)
}

/// # 契約
/// - 拒む: [`compatible_bitmap`] の拒むもの
/// - 後: CreateCompatibleBitmap と同じ ([`compatible_bitmap`]) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_discardable_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32)) -> Result<Reply, End> {
    compatible_bitmap(ctx, "CreateDiscardableBitmap", args)
}

/// 色表 `table` (4 バイトずつの青・緑・赤) のうち、白黒のビットマップで白になる番号。
///
/// # 契約
/// - 後: 白に最も近い (差の二乗の和が最も小さい) 番号で、同じなら前の番号。空なら 0 @kani(gdi_mono_white) @test(sake::guests dibmono::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[[u8; 4]]) -> usize)]
pub(super) fn whitest(table: &[[u8; 4]]) -> usize {
    let mut least = u32::MAX;
    let mut found = 0;
    for (index, [blue, green, red, _]) in table.iter().enumerate() {
        let mut far = 0u32;
        for value in [blue, green, red] {
            far = far.wrapping_add(u32::from(!*value).wrapping_mul(u32::from(!*value)));
        }
        if far < least {
            least = far;
            found = index;
        }
    }
    found
}

/// 見出しの高さの位置。
const HEIGHT: usize = 8;

/// 上から下の DIB の見出しなら、高さを正にした見出しと真。
///
/// # 契約
/// - 拒む: 高さの欄に届かないか、符号を替えられない高さなら `None`
/// - 後: 高さが負なら符号を替えた見出しと真、他は見出しのままと偽 @kani(gdi_upright_header)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Vec<u8>) -> Option<(Vec<u8>, bool)>)]
pub(in crate::win::gdi32) fn upright(mut head: Vec<u8>) -> Option<(Vec<u8>, bool)> {
    let field = head.get_mut(HEIGHT..)?.first_chunk_mut::<4>()?;
    let height = i32::from_le_bytes(*field);
    if height < 0 {
        *field = height.checked_neg()?.to_le_bytes();
    }
    Some((head, height < 0))
}

/// CBM_INIT の DIB を読んで、`format` の幅 × 高さの画素にする。
///
/// # 契約
/// - 拒む: 読めない見出し・色表・画素、`packed::header_of` の断る形、`width` と `height` と違う大きさ、色表のある形式の DIB_RGB_COLORS でない使い方、色表の外の番号の画素なら `End`
/// - 後: 上の行からの画素 (負の高さは上の行から並ぶ)。32 ビットへは BI_RGB の 32 ビットだけ上の 8 ビットも写す。白黒へは、色表のある形式なら [`whitest`] の番号だけ、他は色に使わないビットまで 0 の真っ白だけが白 @test(sake::guests monoblt::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests dibmono::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 3], (Format, u32, u32)) -> Result<Device, End>)]
fn read_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [info, bits, usage]: [u32; 3], (format, width, height): (Format, u32, u32)) -> Result<Device, End> {
    let mut head = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&head, 16) == BI_BITFIELDS {
        head = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO_MASKS).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    }
    // 負の高さは上の行からの並び。符号を外して同じに読み、行を裏返す。
    let (head, top_down) = upright(head).ok_or(unsupported(api, Gdi32Case::PackedSize))?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) => return Err(unsupported(api, Gdi32Case::PackedSize)),
        Header::Unmeasured(case) => return Err(unsupported(api, case)),
    };
    if (layout.width, layout.height) != (width, height) {
        return Err(unsupported(api, Gdi32Case::OtherInitSize));
    }
    let table = host_len(layout.palette_bytes());
    if usage != DIB_RGB_COLORS && table != 0 {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let mut bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), host_len(layout.bits_at)).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    let start = bytes.len().saturating_sub(table);
    if format == Format::Mono && table != 0 && let Some(entries) = bytes.get_mut(start..) {
        // 白になる番号だけを白、他を黒にした色表で読む。
        let entries = entries.as_chunks_mut::<4>().0;
        let white = whitest(entries);
        for (index, entry) in entries.iter_mut().enumerate() {
            *entry = if index == white { [0xFF; 4] } else { [0; 4] };
        }
    }
    bytes.extend(abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits), host_len(layout.bits_len)).or_unsupported(api, Gdi32Case::UnreadablePixels)?);
    let mut pixels = packed::decode(&layout, &bytes).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
    if format == Format::Mono {
        let unused = packed::unused_bits(&layout, &bytes).ok_or(state("DIB の画素"))?;
        for (color, unused) in pixels.colors.iter_mut().zip(unused) {
            let white = *color == device::WHITE;
            *color = if white && !unused { device::WHITE } else { device::BLACK };
        }
    }
    if top_down {
        pixels = pixels.flipped(host_len(width));
    }
    if format == Format::Mono {
        return Ok(Device { width, height, format, pixels: pixels.colors, spare: Spare::Zero });
    }
    Ok(Device { width, height, format, pixels: pixels.colors, spare: pixels.spare.map_or(Spare::Zero, Spare::Kept) })
}

/// # 契約
/// - 拒む: BITMAPINFOHEADER 以外の見出し、DIB セクションを選んだメモリ DC、`read_dib` の拒む CBM_INIT の DIB、画素が多すぎれば `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 見出しが NULL か、知らない `usage` か、幅が負なら ERROR_INVALID_PARAMETER で NULL。幅か高さが 0 なら標準の 1x1 のビットマップ。他は見出しの幅と高さの絶対値の、DC と互換 (NULL の DC は白黒) のビットマップで、CBM_INIT なら画素を DIB のもの (画素が NULL なら 0) にする。CBM_INIT で BITMAPINFO が NULL なら最後のエラーを変えずに NULL @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_di_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, (dc, header, init, bits, info, usage): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDIBitmap";
    if header == 0 || usage >= UNKNOWN_USAGE {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let head = abi::read_vec(ctx.core().process, ctx.env(), Va::new(header), 12).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    if usize::try_from(header_word(&head, 0)) != Ok(INFO) {
        return Err(unsupported(API, Gdi32Case::OtherInfoHeader));
    }
    let (width, height) = match extent(header_word(&head, 4), header_word(&head, 8).cast_signed().unsigned_abs()) {
        Size::Stock => return Ok(Reply::Return(ctx.dll().default_bitmap().0)),
        Size::Negative => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Size::Made(width, height) => (width, height),
    };
    let format = if dc == 0 { Format::Mono } else { compatible(ctx.dll(), API, Hgdi(dc))?.ok_or(unsupported(API, Gdi32Case::NotDc))? };
    let filled = init & CBM_INIT != 0;
    if filled && info == 0 {
        return Ok(Reply::Return(0));
    }
    let made = if filled && bits != 0 { read_dib(ctx, API, [info, bits, usage], (format, width, height))? } else { blank(API, format, width, height)? };
    insert(ctx, made)
}

#[cfg(kani)]
mod proofs;
