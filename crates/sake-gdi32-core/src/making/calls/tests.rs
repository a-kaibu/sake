//! ビットマップを作る関数の性質の試験。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::color::Rgb;
use sake_winapi::args::{Extent, Flags, Hdc, Number};
use sake_winapi::guest::{Guest, Va};

use super::*;

/// 既定のビットマップ、画面の DC。
const DEFAULT: Hgdi = Hgdi(21);
const SCREEN: u32 = 5;
/// BITMAP、BITMAPINFO、画素の番地。
const BITMAP: u32 = 0x1000;
const INFO_AT: u32 = 0x2000;
const BITS: u32 = 0x3000;

/// 足したビットマップを並べる表。
#[derive(Default)]
struct Made(Vec<Device>);

impl Table for Made {
    fn default_bitmap(&self) -> Hgdi {
        DEFAULT
    }

    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        (dc == Hgdi(SCREEN)).then_some(Surface::Screen)
    }

    fn bitmap(&self, _: Hgdi) -> Option<&Bitmap> {
        None
    }

    fn add_bitmap(&mut self, bitmap: Device) -> Option<Hgdi> {
        self.0.push(bitmap);
        Some(Hgdi(100))
    }
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn call<A>(table: &mut Made, memory: &mut BTreeMap<u32, u8>, handler: fn(Making<'_>, A) -> Result<Answer, Halt>, args: A) -> Result<u32, Halt> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    handler(Making { table, guest: Guest::new(memory, process) }, args).map(|answer| answer.value)
}

/// 画素 `pixel` が `blue`, `green`, `red` の順の 4 バイトのときの色。
fn color([blue, green, red, _]: [u8; 4]) -> Rgb {
    Rgb { red, green, blue }
}

proptest! {
    /// create_bitmap と create_bitmap_indirect は 32 ビットの画素をそのまま持つ。大きさが 0 なら標準のビットマップ。
    #[test]
    fn screen_bitmaps_keep_their_pixels(pixels in proptest::collection::vec(any::<[u8; 4]>(), 6)) {
        let (mut table, mut memory) = (Made::default(), BTreeMap::new());
        memory.extend((BITS..).zip(pixels.concat()));
        let args = (Extent(3), Extent(2), Number(1), Number(32), Va::new(BITS));
        prop_assert_eq!(call(&mut table, &mut memory, create_bitmap, args), Ok(100));
        let mut fields = words(&[0, 3, 2, 12]);
        fields.extend([1, 0, 32, 0]);
        fields.extend(BITS.to_le_bytes());
        memory.extend((BITMAP..).zip(fields));
        prop_assert_eq!(call(&mut table, &mut memory, create_bitmap_indirect, (Va::new(BITMAP),)), Ok(100));
        let wanted: Vec<Rgb> = pixels.iter().map(|pixel| color(*pixel)).collect();
        prop_assert_eq!(&table.0.first().expect("一つ目").pixels, &wanted);
        prop_assert_eq!(&table.0.get(1).expect("二つ目").pixels, &wanted);
        let empty = (Extent(0), Extent(2), Number(1), Number(32), Va::new(0));
        prop_assert_eq!(call(&mut table, &mut memory, create_bitmap, empty), Ok(DEFAULT.0));
    }

    /// create_compatible_bitmap と create_discardable_bitmap は DC と互換の形式で全て 0、DC でなければ NULL。
    #[test]
    fn compatible_bitmaps_are_blank(width in 1i32..8, height in 1i32..8) {
        let (mut table, mut memory) = (Made::default(), BTreeMap::new());
        let args = (Hdc(SCREEN), Extent(width), Extent(height));
        prop_assert_eq!(call(&mut table, &mut memory, create_compatible_bitmap, args), Ok(100));
        prop_assert_eq!(call(&mut table, &mut memory, create_discardable_bitmap, args), Ok(100));
        prop_assert_eq!(call(&mut table, &mut memory, create_compatible_bitmap, (Hdc(9), Extent(width), Extent(height))), Ok(0));
        for made in &table.0 {
            prop_assert_eq!((made.format, made.pixels.iter().all(|pixel| *pixel == BLACK)), (Format::Screen, true));
        }
    }

    /// create_di_bitmap は CBM_INIT の 32 ビットの DIB の画素を、負の高さなら上の行から写す。
    #[test]
    fn initialised_dib_bitmaps_take_the_pixels(pixels in proptest::collection::vec(any::<[u8; 4]>(), 4), top_down in any::<bool>()) {
        let (mut table, mut memory) = (Made::default(), BTreeMap::new());
        let height = if top_down { -2i32 } else { 2 };
        let mut info = words(&[40, 2, height.cast_unsigned()]);
        info.extend([1, 0, 32, 0]);
        info.extend(words(&[0; 6]));
        memory.extend((INFO_AT..).zip(info));
        memory.extend((BITS..).zip(pixels.concat()));
        let args = (Hdc(SCREEN), Va::new(INFO_AT), Flags(4), Va::new(BITS), Va::new(INFO_AT), Number(0));
        prop_assert_eq!(call(&mut table, &mut memory, create_di_bitmap, args), Ok(100));
        let rows: Vec<&[[u8; 4]]> = if top_down { pixels.chunks(2).collect() } else { pixels.chunks(2).rev().collect() };
        let wanted: Vec<Rgb> = rows.concat().into_iter().map(color).collect();
        prop_assert_eq!(&table.0.first().expect("一つ").pixels, &wanted);
    }

    /// apply_screen_bits は揃った 4 バイトの画素だけを上から写し、残りの画素は変えない。
    #[test]
    fn screen_rows_fill_from_the_top(bytes in proptest::collection::vec(any::<u8>(), 0..24)) {
        let mut device = blank(Format::Screen, Size { width: 2, height: 2 }).expect("大きさ");
        apply_screen_bits(&mut device, &bytes);
        let mut wanted: Vec<Rgb> = bytes.as_chunks::<4>().0.iter().take(4).map(|pixel| color(*pixel)).collect();
        wanted.resize(4, BLACK);
        prop_assert_eq!(device.pixels, wanted);
    }
}
