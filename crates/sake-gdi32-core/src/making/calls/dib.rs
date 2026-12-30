//! CreateDIBitmap: 見出しの大きさの、DC と互換のビットマップを作り、CBM_INIT なら DIB の画素で埋める。

use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent, host_len};
use sake_winapi::args::{Flags, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Making, blank, compatible, insert, refused};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::making::{Extents, extent, header_word, upright, whiten_table};
use crate::mono::{BLACK, WHITE};
use crate::packed::{self, Header};
use crate::state::{Device, Format, Spare};

/// CBM_INIT。
const CBM_INIT: u32 = 4;
/// DIB_RGB_COLORS と、色の表の使い方の知らない値の始め (DIB_PAL_INDICES の 2 の次)。
const DIB_RGB_COLORS: u32 = 0;
const UNKNOWN_USAGE: u32 = 3;
/// BI_BITFIELDS (16 ビットの画素のマスクが見出しに続く)。
const BI_BITFIELDS: u32 = 3;
/// BITMAPINFOHEADER の長さと、BI_BITFIELDS のマスクまでの長さ。
const INFO: usize = 40;
const INFO_MASKS: usize = 52;

/// CBM_INIT の DIB の番地と色の使い方。
#[derive(Clone, Copy)]
struct Init {
    info: Va,
    bits: Va,
    usage: u32,
}

/// CBM_INIT の DIB を読んで、`format` の `size` の画素にする。
///
/// 上の行からの画素 (負の高さは上の行から並ぶ)。32 ビットへは BI_RGB の 32 ビットだけ上の 8 ビットも写す。白黒へは、
/// 色表のある形式なら白に最も近い番号だけ、他は色に使わないビットまで 0 の真っ白だけが白。
///
/// # Errors
///
/// 読めない見出し・色表・画素、測っていない形、違う大きさ、色表のある形式の DIB_RGB_COLORS でない使い方、色表の外の
/// 番号の画素。
fn read_dib(guest: &mut Guest<'_>, Init { info, bits, usage }: Init, format: Format, size: Size<u32>) -> Result<Device, Halt> {
    let unreadable = Gdi32Case::UnreadableBitmapInfo;
    let mut head = refuse_fault(guest.read_vec(info, INFO), unreadable)?;
    if header_word(&head, 16) == BI_BITFIELDS {
        head = refuse_fault(guest.read_vec(info, INFO_MASKS), unreadable)?;
    }
    // 負の高さは上の行からの並び。符号を外して同じに読み、行を裏返す。
    let (head, top_down) = upright(head).ok_or(refused(Gdi32Case::PackedSize))?;
    let layout = match packed::header_of(&head) {
        Header::Layout(layout) => layout,
        Header::TopDown(_) => return Err(refused(Gdi32Case::PackedSize)),
        Header::Unmeasured(why) => return Err(refused(Gdi32Case::from(why))),
    };
    let Size { width, height } = size;
    if (layout.width, layout.height) != (width, height) {
        return Err(refused(Gdi32Case::OtherInitSize));
    }
    let table = host_len(layout.palette_bytes());
    if usage != DIB_RGB_COLORS && table != 0 {
        return Err(refused(Gdi32Case::DibPalColors));
    }
    let mut bytes = refuse_fault(guest.read_vec(info, host_len(layout.bits_at)), unreadable)?;
    if format == Format::Mono && table != 0 {
        // 白になる番号だけを白、他を黒にした色表で読む。
        whiten_table(&mut bytes, table);
    }
    bytes.extend(refuse_fault(guest.read_vec(bits, host_len(layout.bits_len)), Gdi32Case::UnreadablePixels)?);
    let mut pixels = packed::decode(&layout, &bytes).ok_or(refused(Gdi32Case::PixelOutsideColorTable))?;
    if format == Format::Mono {
        let unused = packed::unused_bits(&layout, &bytes).ok_or(Halt::Broken(Broken::State("DIB の画素")))?;
        for (color, unused) in pixels.colors.iter_mut().zip(unused) {
            *color = if *color == WHITE && !unused { WHITE } else { BLACK };
        }
    }
    if top_down {
        pixels = pixels.flipped(host_len(width));
    }
    let spare = if format == Format::Mono { Spare::Zero } else { pixels.spare.map(Spare::Kept).absent(Absent::Omitted, Spare::Zero) };
    Ok(Device { width, height, format, pixels: pixels.colors, spare })
}

/// `CreateDIBitmap` の引数: DC、見出し、初期化の印、画素、BITMAPINFO、色の使い方。
type DiArgs = (Hdc, Va, Flags, Va, Va, Number);

/// `CreateDIBitmap`: 見出しの大きさの、DC と互換のビットマップを作る。
///
/// 見出しが NULL か知らない `usage` か幅が負なら ERROR_INVALID_PARAMETER で NULL。幅か高さが 0 なら
/// 標準の 1x1。他は DC と互換 (NULL の DC は白黒) のビットマップで、CBM_INIT なら画素を DIB のものにする。CBM_INIT で
/// BITMAPINFO が NULL なら最後のエラーを変えずに NULL。
///
/// # Errors
///
/// BITMAPINFOHEADER 以外の見出し、DIB セクションを選んだメモリ DC、読めない DIB、多すぎる画素、ハンドルが尽きたとき。
pub fn create_di_bitmap(making: Making<'_>, (dc, header, init, bits, info, usage): DiArgs) -> Result<Answer, Halt> {
    let Making { table, mut guest } = making;
    if header.get() == 0 || usage.0 >= UNKNOWN_USAGE {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let head = refuse_fault(guest.read_vec(header, 12), Gdi32Case::UnreadableBitmapInfo)?;
    if usize::try_from(header_word(&head, 0)) != Ok(INFO) {
        return Err(refused(Gdi32Case::OtherInfoHeader));
    }
    let size = match extent(Size { width: header_word(&head, 4), height: header_word(&head, 8).cast_signed().unsigned_abs() }) {
        Extents::Stock => return Ok(Answer::new(table.default_bitmap().0)),
        Extents::Negative => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Extents::Made(size) => size,
    };
    let format = if dc.0 == 0 { Format::Mono } else { compatible(table, Hgdi(dc.0))?.ok_or(refused(Gdi32Case::NotDc))? };
    let filled = init.0 & CBM_INIT != 0;
    if filled && info.get() == 0 {
        return Ok(Answer::new(0));
    }
    let made = if filled && bits.get() != 0 { read_dib(&mut guest, Init { info, bits, usage: usage.0 }, format, size)? } else { blank(format, size)? };
    insert(table, made)
}
