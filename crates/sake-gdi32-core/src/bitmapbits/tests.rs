//! ビット列の読み書きの性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::color::Rgb;
use sake_winapi::args::{DataLength, Hbitmap};

use super::*;
use crate::state::Spare;

const BITMAP: u32 = 7;
const BITS: u32 = 0x1000;

struct Model(Bitmap);

impl Table for Model {
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        (handle == Hgdi(BITMAP)).then_some(&self.0)
    }

    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        match &mut self.0 {
            Bitmap::Device(device) if handle == Hgdi(BITMAP) => Some(device),
            Bitmap::Device(_) | Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_) => None,
        }
    }
}

fn model() -> Model {
    let black = Rgb { red: 0, green: 0, blue: 0 };
    Model(Bitmap::Device(Device { width: 2, height: 2, format: Format::Screen, pixels: vec![black; 4], spare: Spare::Zero }))
}

fn call(model: &mut Model, memory: &mut BTreeMap<u32, u8>, handler: fn(Bits<'_>, (Hbitmap, DataLength, Va)) -> Result<Answer, Halt>, (bitmap, count): (u32, u32)) -> Result<u32, Halt> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    handler(Bits { table: model, guest: Guest::new(memory, process) }, (Hbitmap(bitmap), DataLength(count), Va::new(BITS))).map(|answer| answer.value)
}

proptest! {
    #[test]
    fn written_bits_read_back(written in any::<[u8; 16]>(), count in 0_u32..24) {
        let mut model = model();
        let mut memory: BTreeMap<u32, u8> = (BITS..).zip(written).collect();
        let used = count.min(16);
        let got = call(&mut model, &mut memory, set_bitmap_bits, (BITMAP, count));
        if count <= 16 {
            prop_assert_eq!(got, Ok(used));
        }
        let mut out: BTreeMap<u32, u8> = (BITS..).zip([0_u8; 16]).collect();
        prop_assert_eq!(call(&mut model, &mut out, get_bitmap_bits, (BITMAP, u32::MAX)), Ok(16));
        for (at, byte) in (BITS..).zip(written).take(usize::clamped(used)) {
            prop_assert_eq!(out.get(&at), Some(&byte));
        }
    }

    #[test]
    fn only_a_device_bitmap_has_bits(handle in any::<u32>(), count in any::<u32>()) {
        prop_assume!(handle != BITMAP);
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        prop_assert_eq!(call(&mut model(), &mut memory, get_bitmap_bits, (handle, count)), Ok(0));
        prop_assert_eq!(call(&mut model(), &mut memory, set_bitmap_bits, (handle, count)), Ok(0));
    }
}
