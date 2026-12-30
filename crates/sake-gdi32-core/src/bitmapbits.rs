//! 装置のビットマップのビット列を読み書きする関数: `GetBitmapBits`・`SetBitmapBits`。
//!
//! Windows 実機 (guest/devbitmap.golden・guest/loadbitmap.golden・guest/ddbtops.golden) で測った。白黒は行を 16 ビットへ
//! 揃えたビット、32 ビットは上の行から一画素 4 バイトの青・緑・赤・上の 8 ビット。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::Clamped;
use sake_winapi::args::{DataLength, Hbitmap};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::dibits::{mono_bytes, pixel_bytes};
use crate::making::{apply_mono_bits, apply_screen_bits};
use crate::mono;
use crate::state::{Bitmap, Device, Format};

/// 処理の関数が借りる状態。
pub trait Table {
    /// ビットマップの中身。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// 装置のビットマップの画素。
    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device>;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Bits<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// ビット列を置くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 32 ビットの装置のビットマップのビット列 (上の行から、一画素 4 バイトの青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 後: 画素ごとに青・緑・赤と上の 8 ビットの 4 バイト @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_screen_bits_spare)
fn screen_bits(device: &Device) -> Vec<u8> {
    let raws = device.every_raw();
    let mut bytes = Vec::with_capacity(size_of_val(raws.as_slice()));
    for raw in &raws {
        bytes.extend_from_slice(&raw.to_le_bytes());
    }
    bytes
}

/// `GetBitmapBits`: 写したバイト数 (ビットマップのバイト数と `count` の小さい方。負の `count` は全部) を返す。NULL や
/// ビットマップでなければ 0。最後のエラーは変えない。
///
/// # Errors
///
/// 書けない出力先。
pub fn get_bitmap_bits(mut lent: Bits<'_>, (bitmap, count, bits): (Hbitmap, DataLength, Va)) -> Result<Answer, Halt> {
    let Some(Bitmap::Device(device)) = lent.table.bitmap(Hgdi(bitmap.0)) else {
        return Ok(Answer::new(0));
    };
    let bytes = match device.format {
        Format::Mono => mono::bits(&device.pixels, Size { width: device.width, height: device.height }),
        Format::Screen => screen_bits(device),
    };
    let total = bytes.len();
    let want = if count.0.cast_signed() < 0 { total } else { usize::clamped(count.0).min(total) };
    if bits.get() != 0 && want > 0 {
        let Some(head) = bytes.get(..want) else { return Err(Halt::Broken(Broken::State("ビットマップの画素の長さ"))) };
        refuse_fault(lent.guest.write(bits, head), Gdi32Case::UnwritableOut)?;
    }
    Ok(Answer::new(u32::clamped(want)))
}

/// `SetBitmapBits`: 使ったバイト数 (ビットマップのバイト数と `count` の小さい方) を返す。NULL やビットマップでなければ 0。
/// 最後のエラーは変えない。
///
/// # Errors
///
/// 読めないビット列。
pub fn set_bitmap_bits(mut lent: Bits<'_>, (bitmap, count, bits): (Hbitmap, DataLength, Va)) -> Result<Answer, Halt> {
    let handle = Hgdi(bitmap.0);
    let Some(Bitmap::Device(device)) = lent.table.bitmap(handle) else {
        return Ok(Answer::new(0));
    };
    let total = match device.format {
        Format::Mono => mono_bytes(Size { width: device.width, height: device.height }),
        Format::Screen => pixel_bytes(device.pixels.len()),
    };
    let want = usize::clamped(count.0).min(total);
    let bytes = refuse_fault(lent.guest.read_vec(bits, want), Gdi32Case::UnreadableBits)?;
    let Some(device) = lent.table.device_mut(handle) else {
        return Err(Halt::Broken(Broken::State("ビットマップの参照")));
    };
    match device.format {
        Format::Mono => apply_mono_bits(device, &bytes),
        Format::Screen => {
            let mut whole = screen_bits(device);
            for (slot, byte) in whole.iter_mut().zip(&bytes) {
                *slot = *byte;
            }
            apply_screen_bits(device, &whole);
        }
    }
    Ok(Answer::new(u32::clamped(want)))
}
