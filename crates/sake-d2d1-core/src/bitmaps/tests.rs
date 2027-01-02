use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::form::Format;

use super::copying::{CopyFromBitmap, CopyFromMemory};
use super::*;
use super::mapping::{Map, Unmap};
use sake_winapi::args::EnumNumber;
use crate::bitmaps::mapping::Mapping;
use crate::surfaces::{Replied, Wanting};
use sake_winapi::step::{Operation, Step};
use crate::cases::D2d1Case;
use crate::tests::{put, words};

/// 番地 1 と 2 にビットマップ、番地 3 に DXGI の面のビットマップがある。
struct Two {
    images: [Image; 2],
    dots: [Real; 2],
}

impl Bitmaps for Two {
    fn shape(&self, at: u32) -> Result<Shape, Halt> {
        let image = self.images.get(usize::try_from(at.wrapping_sub(1)).unwrap()).ok_or(Halt::Refused(D2d1Case::NotObject.into()))?;
        Ok(Shape { pixels: image.pixels(), format: image.format(), scale: [Real::ONE; 2], dots: self.dots })
    }

    fn image(&mut self, at: u32) -> Result<&mut Image, Halt> {
        if at == 3 {
            return Err(Halt::Refused(D2d1Case::SurfacePixels.into()));
        }
        self.images.get_mut(usize::try_from(at.wrapping_sub(1)).unwrap()).ok_or(Halt::Refused(D2d1Case::NotObject.into()))
    }

    fn surfaced(&self, at: u32) -> Result<bool, Halt> {
        Ok(at == 3)
    }

    fn forget(&mut self) {}

    fn mapping(&self, _: u32) -> Result<Mapping, Halt> {
        Ok(Mapping::Unmappable)
    }

    fn set_mapped(&mut self, _: u32, _: Option<u32>) {}
}

struct World {
    two: Two,
    memory: BTreeMap<u32, u8>,
}

fn world(alpha: u32) -> World {
    let image = |alpha| Image::new([2, 2], Format { code: 87, alpha }).unwrap();
    World { two: Two { images: [image(1), image(alpha)], dots: [Real::ONE; 2] }, memory: (0x100..0x180).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn held(&mut self) -> Held<'_> {
        Held { bitmaps: &mut self.two, guest: Guest::sole(&mut self.memory) }
    }

    fn pixels(&mut self, at: u32) -> Vec<u8> {
        let image = self.two.image(at).unwrap();
        (0..2).flat_map(|y| image.row(Point { x: 0, y }, 2).unwrap().to_vec()).collect()
    }
}

proptest! {
    #[test]
    fn surfaces_are_loaded_and_stored(pitch in 0u32..16) {
        let mut world = world(1);
        let call = (ComObject(3), Va::new(0), Va::new(0x100), DataLength(pitch));
        let Ok(Step::Ask(Wanting::Snapshot(3), next)) = CopyFromMemory::start(world.held(), call) else { panic!("面を読む") };
        // 模型は面の画素を持たないので、読んだ後の写しは断る。
        prop_assert!(CopyFromMemory::resume(world.held(), next, Replied::Word(0)).is_err());
        let null = Va::new(0);
        let itself = CopyFromBitmap::start(world.held(), (ComObject(3), null, ComObject(3), null));
        prop_assert!(matches!(itself, Ok(Step::Done(answer)) if answer == Answer::new(E_INVALIDARG)));
        let Ok(Step::Ask(Wanting::Snapshot(3), next)) = CopyFromBitmap::start(world.held(), (ComObject(1), null, ComObject(3), null)) else { panic!("元を読む") };
        prop_assert!(CopyFromBitmap::resume(world.held(), next, Replied::Word(0)).is_err());
        let plain = CopyFromBitmap::start(world.held(), (ComObject(1), null, ComObject(2), null));
        prop_assert!(matches!(plain, Ok(Step::Done(answer)) if answer == Answer::new(0)));
    }

    #[test]
    fn memory_rows_are_copied(pixels in any::<[u32; 4]>(), this in 1u32..3) {
        let mut world = world(1);
        put(&mut world.memory, 0x100, &pixels);
        let call = (ComObject(this), Va::new(0), Va::new(0x100), DataLength(8));
        prop_assert_eq!(copy_from_memory(world.held(), call), Ok(Answer::new(0)));
        let expected: Vec<u8> = pixels.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
        prop_assert_eq!(world.pixels(this), expected);
        prop_assert!(copy_from_memory(world.held(), (ComObject(this), Va::new(0), Va::new(0x200), DataLength(8))).is_err());
        prop_assert_eq!(copy_from_memory(world.held(), (ComObject(this), Va::new(0), Va::new(0), DataLength(8))), Err(Halt::Refused(D2d1Case::NullPointer.into())));
        let mut guest = Guest::sole(&mut world.memory);
        prop_assert_eq!(fill_rows(&mut guest, world.two.image(this).unwrap(), Area::whole([2, 2].into()), (Va::new(0x100), 8)), Ok(()));
    }

    #[test]
    fn bitmaps_are_copied(pixels in any::<[u32; 4]>()) {
        let mut world = world(1);
        put(&mut world.memory, 0x100, &pixels);
        prop_assert_eq!(copy_from_memory(world.held(), (ComObject(2), Va::new(0), Va::new(0x100), DataLength(8))), Ok(Answer::new(0)));
        let null = Va::new(0);
        prop_assert_eq!(copy_from_bitmap(world.held(), (ComObject(1), null, ComObject(2), null)), Ok(Answer::new(0)));
        prop_assert_eq!(world.pixels(1), world.pixels(2));
        prop_assert_eq!(copy_from_bitmap(world.held(), (ComObject(1), null, ComObject(1), null)), Ok(Answer::new(E_INVALIDARG)));
        put(&mut world.memory, 0x140, &[1, 1]);
        let before = world.pixels(1);
        let source = world.two.image(2).unwrap().clone();
        prop_assert_eq!(copy(world.held(), (ComObject(1), Va::new(0x140)), &source, null), Ok(Answer::new(0)));
        prop_assert_eq!(&world.pixels(1)[..12], &before[..12]);
        prop_assert_eq!(&world.pixels(1)[12..], &before[..4]);
        prop_assert!(copy_from_bitmap(world.held(), (ComObject(3), null, ComObject(1), null)).is_err());
    }

    #[test]
    fn values_are_answered(alpha in 1u32..4, dots in any::<[u32; 2]>()) {
        let mut world = world(alpha);
        world.two.dots = dots.map(Real::from_bits);
        let this = ComObject(2);
        let out = Va::new(0x100);
        prop_assert_eq!(get_size(world.held(), (this, out)), Ok(Answer::new(0x100)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 2), vec![Real::from_int(2).bits(); 2]);
        prop_assert_eq!(get_pixel_size(world.held(), (this, out)), Ok(Answer::new(0x100)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 2), vec![2, 2]);
        prop_assert_eq!(get_pixel_format(world.held(), (this, out)), Ok(Answer::new(0x100)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 2), vec![87, alpha]);
        prop_assert_eq!(get_dpi(world.held(), (this, out, Va::new(0x104))), Ok(Answer::new(0)));
        prop_assert_eq!(words(&mut world.memory, 0x100, 2), dots.to_vec());
        let other = ComObject(9);
        prop_assert!(get_size(world.held(), (other, out)).is_err());
        prop_assert!(copy_from_memory(world.held(), (other, Va::new(0), out, DataLength(8))).is_err());
    }
}

/// 番地 1 の一つだけの、CPU で読むビットマップ。
struct Readable {
    image: Image,
    mapped: Option<u32>,
}

impl Bitmaps for Readable {
    fn shape(&self, _: u32) -> Result<Shape, Halt> {
        Ok(Shape { pixels: self.image.pixels(), format: self.image.format(), scale: [Real::ONE; 2], dots: [Real::ONE; 2] })
    }

    fn image(&mut self, _: u32) -> Result<&mut Image, Halt> {
        Ok(&mut self.image)
    }

    fn surfaced(&self, _: u32) -> Result<bool, Halt> {
        Ok(false)
    }

    fn forget(&mut self) {}

    fn mapping(&self, _: u32) -> Result<Mapping, Halt> {
        Ok(self.mapped.map_or(Mapping::Readable, Mapping::Mapped))
    }

    fn set_mapped(&mut self, _: u32, block: Option<u32>) {
        self.mapped = block;
    }
}

#[test]
fn a_readable_bitmap_is_mapped_once() {
    let mut bitmaps = Readable { image: Image::new([2, 2], Format { code: 87, alpha: 1 }).unwrap(), mapped: None };
    let mut memory: BTreeMap<u32, u8> = (0x100..0x180).map(|at| (at, 0xEE)).collect();
    macro_rules! held {
        () => {
            Held { bitmaps: &mut bitmaps, guest: Guest::sole(&mut memory) }
        };
    }
    let call = (ComObject(1), EnumNumber(1), Va::new(0x100));
    let Ok(Step::Ask(Wanting::Allocate(16), next)) = Map::start(held!(), call) else { panic!("区画を取る") };
    assert!(matches!(Map::resume(held!(), next, Replied::Word(0x140)), Ok(Step::Done(answer)) if answer == Answer::new(0)));
    assert_eq!(words(&mut memory, 0x100, 2), vec![8, 0x140]);
    assert!(matches!(Map::start(held!(), call), Ok(Step::Done(answer)) if answer == Answer::new(0x8899_0001)));
    let written = (ComObject(1), EnumNumber(2), Va::new(0x100));
    assert!(matches!(Map::start(held!(), written), Ok(Step::Done(answer)) if answer == Answer::new(E_INVALIDARG)));
    let Ok(Step::Ask(Wanting::Free(0x140), next)) = Unmap::start(held!(), (ComObject(1),)) else { panic!("区画を返す") };
    assert!(matches!(Unmap::resume(held!(), next, Replied::Word(0)), Ok(Step::Done(answer)) if answer == Answer::new(0)));
    assert!(matches!(Unmap::start(held!(), (ComObject(1),)), Ok(Step::Done(answer)) if answer == Answer::new(0x8899_0001)));
}
