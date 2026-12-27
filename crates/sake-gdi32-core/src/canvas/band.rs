//! 描く先の行の帯の読み書き。

use core::ops::Range;

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::Canvas;
use super::target::{Pixels, broken};
use crate::paint::words;
use crate::state::{Bitmap, Format};
use crate::surface::{Area, Band, Rgb};

/// 白黒のビットマップの白。
const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
/// 白黒のビットマップの黒。
const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };

/// 矩形 `area` (面の中) を含む行の帯。一行だけの矩形なら、その列だけの帯 (`SetPixel`・`GetPixel` が行の全体を読み書きしない)。
///
/// # Errors
///
/// 面の外の行。
pub fn band_of(pixels: &Pixels, area: Area) -> Result<Band, Halt> {
    let row = |value: i64| u32::try_from(value).map_err(|_| broken("面の外の行"));
    let (top, bottom) = (row(area.top)?, row(area.bottom)?);
    let layout = pixels.layout();
    let band = if top.checked_add(1) == Some(bottom) { layout.span(top, row(area.left)?..row(area.right)?) } else { layout.band(top..bottom) };
    band.ok_or(broken("面の外の行"))
}

/// 帯の面の中のバイトの範囲。
fn range(band: Band) -> Result<Range<usize>, Halt> {
    band.range().ok_or(broken("帯の長さ"))
}

/// DIB のメモリの失敗。上限と壊れた状態はそのまま、読み書きできないメモリは壊れた状態。
const fn unreachable_dib(halt: Halt, what: &'static str) -> Halt {
    if matches!(halt, Halt::Fault(_)) { broken(what) } else { halt }
}

/// 帯を読む。
///
/// # Errors
///
/// 読めない DIB のメモリ、無い面かビットマップ、既定のビットマップ。
pub fn read(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, pixels: &Pixels, band: Band) -> Result<Vec<u8>, Halt> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = band.address(dib.bits.get()).ok_or(broken("DIB の位置"))?;
            let mut bytes = vec![0; range(band)?.len()];
            guest.read_into(Va::new(at), &mut bytes).map_err(|halt| unreachable_dib(halt, "DIB のメモリを読めない"))?;
            Ok(bytes)
        }
        Pixels::Window { pane, .. } => canvas.surfaces_mut().pixels_in(*pane, range(band)?).ok_or(broken("DC のウィンドウが無い")),
        Pixels::Device { bitmap, .. } => {
            let Some(Bitmap::Device(device)) = canvas.bitmap(*bitmap) else { return Err(broken("装置のビットマップが無い")) };
            let range = range(band)?;
            let mut bytes = Vec::with_capacity(range.len());
            let cells = words(range);
            let mut raws = Vec::with_capacity(cells.len());
            device.raws(cells, &mut raws).ok_or(broken("装置のビットマップの外の帯"))?;
            bytes.extend(raws.iter().flat_map(|raw| raw.to_le_bytes()));
            Ok(bytes)
        }
        Pixels::Nowhere { .. } => Err(broken("既定のビットマップの帯の読み込み")),
    }
}

/// 帯を書き戻す。
///
/// # Errors
///
/// 書けない DIB のメモリ、無い面かビットマップ、面の外の帯、白黒のビットマップへの白と黒でない画素、既定のビットマップ。
pub fn write(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, pixels: &Pixels, band: Band, bytes: &[u8]) -> Result<(), Halt> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = band.address(dib.bits.get()).ok_or(broken("DIB の位置"))?;
            guest.write(Va::new(at), bytes).map_err(|halt| unreachable_dib(halt, "DIB のメモリへ書けない"))
        }
        Pixels::Window { pane, .. } => {
            let range = range(band)?;
            if range.len() != bytes.len() {
                return Err(broken("帯と画素の長さが違う"));
            }
            canvas.surfaces_mut().write(*pane, range.start, bytes).ok_or(broken("DC のウィンドウが無いか、面の外の帯"))
        }
        Pixels::Device { bitmap, format, .. } => {
            let range = range(band)?;
            let device = canvas.device_mut(*bitmap).ok_or(broken("装置のビットマップが無い"))?;
            let cells = words(range);
            let slots = device.pixels.get_mut(cells.clone()).ok_or(broken("装置のビットマップの外の帯"))?;
            for (slot, &[blue, green, red, _]) in slots.iter_mut().zip(bytes.as_chunks::<4>().0) {
                let color = Rgb { red, green, blue };
                // 白黒のビットマップへ書けるのは白か黒だけ (ブラシは丸めてあり、色の転送元は BitBlt が拒む)。
                if *format == Format::Mono && color != WHITE && color != BLACK {
                    return Err(broken("白黒のビットマップへの白と黒でない画素"));
                }
                *slot = color;
            }
            device.write_spare(cells.start, bytes);
            Ok(())
        }
        Pixels::Nowhere { .. } => Err(broken("既定のビットマップの帯への書き込み")),
    }
}
