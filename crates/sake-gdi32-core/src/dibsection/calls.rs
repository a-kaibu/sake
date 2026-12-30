//! `CreateDIBSection`。

use kome::Resource;
use sake_core::end::Broken;
use sake_num::host_len;
use sake_raster::pixels::Masks;
use sake_save::Save;
use sake_winapi::alloc::{DibPages, Mapping};
use sake_kernel32_core::handles::Handle;
use sake_winapi::args::{Hdc, Number, Offset};
use sake_winapi::portable::WordOut;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{DibUsage, dib_usage};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::making::header_word;
use crate::measures::table_colors;
use crate::selecting::no_pixels;
use crate::state::Dib;
use crate::surface::{Depth, Layout, Quad};
use crate::tile::table_len;

#[cfg(test)]
mod tests;

/// BITMAPINFOHEADER の大きさ。
const HEADER_LEN: usize = 40;
/// BI_RGB と BI_BITFIELDS。
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

/// DIB のビットマップを覚える表。
pub trait Table {
    /// DIB を覚えてハンドルを返す。ハンドルが尽きれば `None`。
    fn insert_dib(&mut self, dib: Dib) -> Option<Hgdi>;
}

/// `CreateDIBSection` の借りる状態。
pub struct Sections<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 画素のメモリを確保した後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Mapped {
    bits_out: WordOut,
    layout: Layout,
    palette: Vec<Quad>,
}

/// 見出しから読んだ DIB の形。
enum Shape {
    /// 画素の無い大きさ。
    Empty,
    /// 画素を持つ DIB と色表。
    Pixels(Layout, Vec<Quad>),
}

fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// ppvBits が NULL でなければ `value` を書く。
fn put_bits(guest: &mut Guest<'_>, out: WordOut, value: u32) -> Result<(), Halt> {
    if out.at().get() == 0 {
        return Ok(());
    }
    let encoded = out.encoded(value);
    refuse_fault(guest.write(out.at(), &encoded), Gdi32Case::UnwritableBitsPointer)
}

/// 見出しの圧縮とビット数から画素の形を決める。
fn depth_of(guest: &mut Guest<'_>, info: Va, header: &[u8]) -> Result<Depth, Halt> {
    let [planes_low, planes_high, bits_low, bits_high] = header_word(header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(refused(Gdi32Case::PlanesNotOne));
    }
    let bits = u16::from_le_bytes([bits_low, bits_high]);
    let compression = header_word(header, 16);
    if compression == BI_RGB {
        return Depth::from_bits(bits).ok_or_else(|| refused(Gdi32Case::OtherBitCount));
    }
    if compression != BI_BITFIELDS || bits != 16 {
        return Err(refused(Gdi32Case::OtherCompressionNot16Bitfields));
    }
    // 5-6-5 のマスクだけを扱う。マスクは見出しに続く 3 DWORD。
    let after = info.checked_add(40).ok_or_else(|| refused(Gdi32Case::UnreadableBitmapInfo))?;
    let masks = refuse_fault(guest.read_vec(after, 12), Gdi32Case::UnreadableBitmapInfo)?;
    if masks != Masks::RGB565.bitfields() {
        return Err(refused(Gdi32Case::MaskNot565));
    }
    Ok(Depth::Rgb565)
}

/// 色表のあるビット数の色表を読む。
fn palette_of(guest: &mut Guest<'_>, info: Va, header: &[u8], depth: Depth, usage: DibUsage) -> Result<Vec<Quad>, Halt> {
    match depth {
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Ok(Vec::new()),
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            if usage == DibUsage::Palette {
                return Err(refused(Gdi32Case::DibPalColors));
            }
            let used = header_word(header, 32);
            let cap = table_colors(depth).ok_or(Halt::Broken(Broken::State("色表の無い深さ")))?;
            let count = if used == 0 { cap } else { used };
            if count > cap {
                return Err(refused(Gdi32Case::ColorsBeyondBitCount));
            }
            let table = info.checked_add(40).ok_or_else(|| refused(Gdi32Case::UnreadableBitmapInfo))?;
            let bytes = refuse_fault(guest.read_vec(table, host_len(table_len(count))), Gdi32Case::UnreadableBitmapInfo)?;
            Ok(bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect())
        }
    }
}

/// BITMAPINFO を読む。
fn shape_of(guest: &mut Guest<'_>, info: Va, usage: DibUsage) -> Result<Shape, Halt> {
    let header = refuse_fault(guest.read_vec(info, HEADER_LEN), Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(refused(Gdi32Case::OtherInfoHeader));
    }
    let depth = depth_of(guest, info, &header)?;
    let size = sake_geom::Size { width: header_word(&header, 4).cast_signed(), height: header_word(&header, 8).cast_signed() };
    if no_pixels(size) {
        return Ok(Shape::Empty);
    }
    let layout = Layout::new(size, depth).ok_or_else(|| refused(Gdi32Case::DibBadSize))?;
    let palette = palette_of(guest, info, &header, depth, usage)?;
    Ok(Shape::Pixels(layout, palette))
}

/// `CreateDIBSection`: ページの境へ揃えた読み書きできるメモリを確保し、ppvBits へその場所を書いて、DIB の
/// ビットマップを作る。
///
/// 範囲の外の使い方 (2 以上) は ppvBits へ NULL を書いて ERROR_INVALID_PARAMETER で NULL。画素の無い大きさは ppvBits へ
/// NULL を書いて NULL で、最後のエラーを変えない (guest/dibdevice.golden の section.*)。色表の無いビット数の
/// DIB_PAL_COLORS は DIB_RGB_COLORS と同じ (guest/dibpal.golden)。
///
/// 色表のあるビット数の DIB_PAL_COLORS、ファイルの写像、読めない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、planes が
/// 1 でない、1・4・8・16・24・32 以外のビット数、BI_RGB でも 16 ビットの BI_BITFIELDS でもない圧縮、5-6-5 でないマスク、
/// 形の作れない大きさ、ビット数の色表を超える色の数、書けない ppvBits は扱わない。
pub struct CreateDibSection;

impl Operation for CreateDibSection {
    type Args = (Hdc, Va, Number, WordOut, Handle, Offset);
    type State<'a> = Sections<'a>;
    type Ask = DibPages;
    type Next = Mapped;

    fn start(lent: Sections<'_>, (_dc, info, usage, bits_out, section, _offset): Self::Args) -> Result<Step<DibPages, Mapped>, Halt> {
        let Sections { table: _, mut guest } = lent;
        let usage = dib_usage(usage.0);
        if usage == DibUsage::Invalid {
            put_bits(&mut guest, bits_out, 0)?;
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        if section.0 != 0 {
            return Err(refused(Gdi32Case::FileMapping));
        }
        match shape_of(&mut guest, info, usage)? {
            Shape::Empty => {
                put_bits(&mut guest, bits_out, 0)?;
                Ok(Step::Done(Answer::new(0)))
            }
            Shape::Pixels(layout, palette) => Ok(Step::Ask(DibPages(layout.bytes()), Mapped { bits_out, layout, palette })),
        }
    }

    fn resume(lent: Sections<'_>, next: Mapped, mapping: Mapping) -> Result<Step<DibPages, Mapped>, Halt> {
        let Sections { table, mut guest } = lent;
        let Mapped { bits_out, layout, palette } = next;
        put_bits(&mut guest, bits_out, mapping.base.get())?;
        let dib = Dib { bits: mapping.base, mapped: mapping.len, layout, palette };
        let handle = table.insert_dib(dib).ok_or(Halt::Exhausted(Resource::Objects))?;
        Ok(Step::Done(Answer::new(handle.0)))
    }
}
