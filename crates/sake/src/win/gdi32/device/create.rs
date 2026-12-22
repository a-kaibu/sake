//! gdi32 の `CreateDIBitmap`: DIB の画素から、画面と同じ形式の装置のビットマップを作る。
//!
//! 規則は全て Windows 実機 (guest/ddbbits.golden) で測った。画素の読み方は LoadBitmapA の詰めた DIB
//! ([`crate::win::gdi32::packed`]) と同じで、見出しと画素が別の番地にあり、上から下の DIB も読む。

use super::{DIB_RGB_COLORS, insert_packed};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::packed::{self, Header, Pixels};
use crate::win::gdi32::{Gdi, Hgdi, Surface};

/// DIB から装置のビットマップを作る関数。
pub static APIS: [Api; 1] = [
    api!(Gdi32, "CreateDIBitmap", create_di_bitmap),
];

/// 画素を `bits` から写す印 (CBM_INIT)。
const CBM_INIT: u32 = 4;
/// 見出しとして読むバイト数 (BITMAPINFOHEADER)。
const INFO: usize = 40;
/// 見出しの後の BI_BITFIELDS のマスクのバイト数。
const MASKS: usize = 12;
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

/// 行の並びの上下を返した画素。
///
/// # 契約
/// - 後: 幅 `width` の行を逆の順に並べた色と残すバイト @test(sake::guests ddbbits::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Pixels, usize) -> Pixels)]
fn flipped(pixels: Pixels, width: usize) -> Pixels {
    let width = width.max(1);
    let mut colors = Vec::with_capacity(pixels.colors.len());
    for row in pixels.colors.chunks(width).rev() {
        colors.extend_from_slice(row);
    }
    let spare = match &pixels.spare {
        Some(kept) => {
            let mut spare = Vec::with_capacity(kept.len());
            for row in kept.chunks(width).rev() {
                spare.extend_from_slice(row);
            }
            Some(spare)
        }
        None => None,
    };
    Pixels { colors, spare }
}

/// # 契約
/// - 拒む: NULL か DC でないハンドルか、メモリの DC、CBM_INIT の他の印、画素か BITMAPINFO か見出しの NULL、見出しと BITMAPINFO の別の番地、DIB_PAL_COLORS、[`packed::header_of`] の測っていない形、読めない中身、色表の外の番号の画素は `Unsupported`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: DIB の画素を写した、画面と同じ 32 ビットの装置のビットマップのハンドル。最後のエラーは変えない @test(sake::guests ddbbits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_di_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, (dc, header, init, bits, info, usage): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDIBitmap";
    match ctx.dll().dc_ref(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Bitmap(_)) => return Err(unsupported(API, Gdi32Case::MemoryDcFormat)),
        Some(_) => {}
        None => return Err(unsupported(API, Gdi32Case::NotDc)),
    }
    if init != CBM_INIT || bits == 0 || info == 0 || header != info {
        return Err(unsupported(API, Gdi32Case::DibitmapWithoutPixels));
    }
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, Gdi32Case::DibPalColors));
    }
    let unreadable = || unsupported(API, Gdi32Case::UnreadableBitmapInfo);
    let mut head = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), INFO).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    let masks = info.checked_add(40).ok_or(unreadable())?;
    if super::header_word(&head, 16) == super::BI_BITFIELDS {
        head.extend(abi::read_vec(ctx.core().process, ctx.env(), Va::new(masks), MASKS).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?);
    }
    let (head, top_down) = upright(head).ok_or(unsupported(API, Gdi32Case::PackedSize))?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) => return Err(unsupported(API, Gdi32Case::PackedSize)),
        Header::Unmeasured(case) => return Err(unsupported(API, case)),
    };
    let mut bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), host_len(layout.bits_at)).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    bytes.extend(abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits), host_len(layout.bits_len)).or_unsupported(API, Gdi32Case::UnreadablePixelMemory)?);
    let pixels = packed::decode(&layout, &bytes).ok_or(unsupported(API, Gdi32Case::PixelOutsideColorTable))?;
    let pixels = if top_down { flipped(pixels, host_len(layout.width)) } else { pixels };
    insert_packed(ctx, layout.width, layout.height, pixels).map(Reply::Return)
}
