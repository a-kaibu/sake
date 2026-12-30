//! `GetDIBits` と `SetDIBits` (guest/compatbits.golden・guest/imagelist.golden・guest/dibpad.golden)。

#[cfg(test)]
mod tests;

mod copy;

use sake_geom::Size;
use sake_num::host_len;
use sake_winapi::args::{Hbitmap, Hdc, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use self::copy::{BI_BITFIELDS, DIB_RGB_COLORS, HEADER_LEN, Image, Store, broken, copy, refused};
use super::{Direction, SCREEN_PLANES_BITS, bit_count, screen_bytes};
use crate::brushing::MONO_TABLE;
use crate::cases::Gdi32Case;
use crate::clipping::Table;
use crate::dc::Hgdi;
use crate::family::stock;
use crate::making::header_word;
use crate::mono::{self, SCREEN_BITS};
use crate::pixels::DEFAULT_PALETTE;
use crate::state::{Bitmap, Device, Format};
use crate::surface::{Depth, Layout, Quad};

/// 32 ビットの `BI_BITFIELDS` の赤・緑・青のマスク。
const MASKS: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];

/// 処理の関数が引数のほかに借りるもの。
pub struct Scanning<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 走査線を置くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 引数の組。
type Args = (Hdc, Hbitmap, Number, Number, Va, Va, Number);

/// 標準のパレットの項目。
fn stock_entries(table: &dyn Table) -> Result<&[u32], Halt> {
    table.palette(stock(DEFAULT_PALETTE)).ok_or_else(|| broken("標準のパレットが無い"))
}

/// GetDIBits が `bits` ビットの形で読む装置のビットマップの画素: 32 ビットは上の 8 ビットまで含む下から上の行、白黒は
/// 1 ビットの下から上の行。
///
/// Windows 実機 (guest/compatbits.golden・guest/imagelist.golden): 走査線の番号と行の向きと欄の書き方は、同じ形の DIB
/// セクションと同じ。
///
/// # 契約
/// - 拒む: 32 ビットの形式で 32・24・16 ビット、白黒で 32・1 ビットの他の形は `OtherDeviceBitmap`、並びを作れない大きさは `DibBadSize`
/// - 後: 下の行から並べた画素と色表 @test(sake::guests compatbits::the_default_host_matches_windows) @test(sake::guests imagelist::the_default_host_matches_windows)
fn readable(device: &Device, bits: u32) -> Result<Image<'static>, Gdi32Case> {
    let (depth, palette): (Depth, &'static [Quad]) = match (device.format, bits) {
        (Format::Screen, 32 | 24 | 16) => (Depth::Rgb32, &[]),
        (Format::Mono, 32 | 1) => (Depth::Indexed1, &MONO_TABLE),
        _ => return Err(Gdi32Case::OtherDeviceBitmap),
    };
    let layout = Layout::new(Size { width: device.width.cast_signed(), height: device.height.cast_signed() }, depth).ok_or(Gdi32Case::DibBadSize)?;
    let stride = host_len(layout.stride());
    let width = host_len(device.width);
    let mut rows = Vec::with_capacity(host_len(layout.bytes()));
    if device.format == Format::Screen {
        for row in device.every_raw().chunks(width.max(1)).rev() {
            rows.extend(row.iter().flat_map(|raw| raw.to_le_bytes()));
        }
        return Ok(Image { store: Store::Host(rows), layout, palette });
    }
    for row in device.pixels.chunks(width.max(1)).rev() {
        let mut line = vec![0u8; stride];
        mono::pack(row, &mut line);
        rows.extend(line);
    }
    Ok(Image { store: Store::Host(rows), layout, palette })
}

/// `GetDIBits`: 画素を読むときは指定の形式へ走査線を写し、行数を返す。
///
/// 照会時はビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、`BI_BITFIELDS`、画素の長さ、他は 0) を書き、32 ビットの
/// `BI_BITFIELDS` なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す。
/// NULL の DC かビットマップは 0。
///
/// # Errors
///
/// DC でないハンドル、読めないビットマップ、読み書きできないメモリ、扱わない形式。
pub fn get_di_bits(mut lent: Scanning<'_>, (dc, bitmap, start, lines, bits, info, usage): Args) -> Result<Answer, Halt> {
    if dc.0 == 0 || bitmap.0 == 0 {
        return Ok(Answer::new(0));
    }
    if lent.table.dc(Hgdi(dc.0)).is_none() {
        return Err(refused(Gdi32Case::NotDc));
    }
    let unreadable = || refused(Gdi32Case::UnreadableBitmapInfo);
    if bits.get() != 0 {
        // 画素の転送: DIB セクションと装置のビットマップからの読み出し (実機で測った規則)。
        let args = [start.0, lines.0, bits.get(), info.get(), usage.0];
        let entries = stock_entries(lent.table)?;
        return match lent.table.bitmap(Hgdi(bitmap.0)) {
            Some(Bitmap::Dib(dib)) => copy(&mut lent.guest, &dib.into(), entries, Direction::Read, args),
            Some(Bitmap::Device(device)) => {
                let wanted = lent.guest.read_vec(info, HEADER_LEN).map_err(|_| unreadable())?;
                let image = readable(device, bit_count(header_word(&wanted, 12))).map_err(refused)?;
                copy(&mut lent.guest, &image, entries, Direction::Read, args)
            }
            Some(Bitmap::Artwork(_)) => Err(refused(Gdi32Case::ArtworkPixels)),
            Some(Bitmap::Default) | None => Err(refused(Gdi32Case::ReadPixelsNotDibSection)),
        };
    }
    let Some(Bitmap::Device(Device { width, height, format: Format::Screen, .. })) = lent.table.bitmap(Hgdi(bitmap.0)) else {
        return Err(refused(Gdi32Case::OtherDeviceBitmap));
    };
    let (width, height) = (*width, *height);
    if start.0 != 0 {
        return Err(refused(Gdi32Case::NonzeroStartScan));
    }
    if usage.0 != DIB_RGB_COLORS {
        return Err(refused(Gdi32Case::DibPalColors));
    }
    let header = lent.guest.read_vec(info, HEADER_LEN).map_err(|_| unreadable())?;
    if usize::try_from(header_word(&header, 0)) != Ok(HEADER_LEN) {
        return Err(refused(Gdi32Case::OtherInfoHeader));
    }
    let count = bit_count(header_word(&header, 12));
    let (at, words) = match (count, header_word(&header, 16)) {
        (0, _) => {
            let image = screen_bytes(Size { width, height });
            (info, vec![40, width, height, SCREEN_PLANES_BITS, BI_BITFIELDS, image, 0, 0, 0, 0])
        }
        (SCREEN_BITS, BI_BITFIELDS) => (Va::new(info.get().wrapping_add(40)), MASKS.to_vec()),
        _ => return Err(refused(Gdi32Case::OtherBitfieldsLayout)),
    };
    let data: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    lent.guest.write(at, &data).map_err(|_| refused(Gdi32Case::UnwritableBitmapInfo))?;
    Ok(Answer::new(lines.0.min(height)))
}

/// `SetDIBits`: バッファの画素を DIB セクションに写す。DC は色表の翻訳にしか要らず、32 ビット同士なら NULL でも写せる
/// (実機で測った規則)。NULL のビットマップは 0。
///
/// # Errors
///
/// DC でないハンドル、DIB セクションでないビットマップ、読み書きできないメモリ、扱わない形式。
pub fn set_di_bits(mut lent: Scanning<'_>, (dc, bitmap, start, lines, bits, info, usage): Args) -> Result<Answer, Halt> {
    if bitmap.0 == 0 {
        return Ok(Answer::new(0));
    }
    if dc.0 != 0 && lent.table.dc(Hgdi(dc.0)).is_none() {
        return Err(refused(Gdi32Case::NotDc));
    }
    let entries = stock_entries(lent.table)?;
    let Some(Bitmap::Dib(dib)) = lent.table.bitmap(Hgdi(bitmap.0)) else {
        return Err(refused(Gdi32Case::NotDibSection));
    };
    copy(&mut lent.guest, &dib.into(), entries, Direction::Write, [start.0, lines.0, bits.get(), info.get(), usage.0])
}
