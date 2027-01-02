use proptest::prelude::*;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::graphics::Target;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_winapi::args::{GpImage, Hdc, Hwnd};
use sake_winapi::device::{DeviceContexts, Windowing};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::Halt;

use super::*;
use crate::cases::GdiplusCase;
use crate::testing::{BASE, Mapped, PLACES, fault};

/// 0x10 は切り抜きのある DC、0x11 は無い DC、0x20 は他の GDI の物。
struct Dcs;

impl DeviceContexts for Dcs {
    fn is_dc(&self, handle: u32) -> Option<bool> {
        match handle {
            0x10 | 0x11 => Some(true),
            0x20 => Some(false),
            _ => None,
        }
    }

    fn chosen_font(&self, _: u32) -> Option<sake_winapi::device::ChosenFont> {
        None
    }

    fn program_clip(&self, handle: u32) -> Option<Vec<[i64; 4]>> {
        (handle == 0x10).then(|| vec![[1, 2, 3, 4]])
    }
}

/// ウィンドウは 0x30 だけ。
struct Screen;

impl Windowing for Screen {
    fn absence(&self, handle: u32) -> Result<Option<WinError>, sake_core::end::Case> {
        match handle {
            0x30 => Ok(None),
            0x31 => Err(GdiplusCase::UnknownObject.into()),
            _ => Ok(Some(WinError::INVALID_WINDOW_HANDLE)),
        }
    }
}

#[derive(Default)]
struct World {
    made: u32,
    graphics: BTreeMap<u32, Graphics>,
    images: BTreeMap<u32, Image>,
    sheets: Sheets,
    stopped: bool,
}

impl World {
    fn state<'a>(&'a mut self, memory: &'a mut Mapped) -> State<'a> {
        State { running: !self.stopped, made: &mut self.made, graphics: &mut self.graphics, images: &self.images, sheets: &self.sheets, dcs: &Dcs, windows: &Screen, guest: memory.guest() }
    }
}

const OUT: Va = Va::new(BASE);

fn told(memory: &Mapped) -> u32 {
    memory.read(BASE).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 描けるものからは描く先を作り、他は NULL を書く。
    #[test]
    fn a_graphics_is_made_from_what_can_be_drawn_on(dc in prop_oneof![Just(0x10_u32), Just(0x11), Just(0x20), 0..8_u32], window in prop_oneof![Just(0_u32), Just(0x30), Just(0x31), 0x40..0x80_u32], format in prop_oneof![Just(PixelFormat::Argb32), Just(PixelFormat::Cmyk32), Just(PixelFormat::Gray16)], running in any::<bool>()) {
        let mut world = World { stopped: !running, ..World::default() };
        let mut memory = Mapped::new(&[0xff; PLACES]);
        let asleep = Ok(answer(Status::NotInitialized));
        let invalid = Ok(answer(Status::InvalidParameter));
        let null = if running { invalid } else { asleep };
        prop_assert_eq!(create_from_dc(world.state(&mut memory), (Hdc(dc), HandleOut::narrow(Va::new(0)))), null);
        prop_assert_eq!(create_from_window(world.state(&mut memory), (Hwnd(window), HandleOut::narrow(Va::new(0)))), null);
        prop_assert_eq!(get_image_graphics_context(world.state(&mut memory), (GpImage(1), HandleOut::narrow(Va::new(0)))), invalid);
        prop_assert_eq!(get_image_graphics_context(world.state(&mut memory), (GpImage(0), HandleOut::narrow(OUT))), invalid);

        let from_dc = create_from_dc(world.state(&mut memory), (Hdc(dc), HandleOut::narrow(OUT))).unwrap();
        if !running {
            prop_assert_eq!(Ok::<_, Halt>(from_dc), asleep);
            prop_assert_eq!(create_from_window(world.state(&mut memory), (Hwnd(window), HandleOut::narrow(OUT))), asleep);
            prop_assert!(world.graphics.is_empty());
            return Ok(());
        }
        match dc {
            0x10 | 0x11 => {
                prop_assert_eq!(from_dc, answer(Status::Ok));
                let made = world.graphics.get(&told(&memory)).unwrap();
                prop_assert_eq!(&made.device, &if dc == 0x10 { clip::covering(&[[1, 2, 3, 4]]) } else { Area::everything() });
            }
            _ => {
                let error = (dc != 0x20).then_some(WinError::INVALID_HANDLE);
                prop_assert_eq!((from_dc.value, from_dc.error, told(&memory)), (Status::OutOfMemory.code(), error, 0));
            }
        }

        let from_window = create_from_window(world.state(&mut memory), (Hwnd(window), HandleOut::narrow(OUT)));
        match window {
            0 | 0x30 => {
                prop_assert_eq!(from_window, Ok(answer(Status::Ok)));
                prop_assert!(world.graphics.contains_key(&told(&memory)));
            }
            0x31 => prop_assert_eq!(from_window, Err(Halt::Refused(GdiplusCase::UnknownObject.into()))),
            _ => {
                let made = from_window.unwrap();
                prop_assert_eq!((made.value, made.error, told(&memory)), (Status::OutOfMemory.code(), Some(WinError::INVALID_WINDOW_HANDLE), 0));
            }
        }

        let sheet = world.sheets.add(Plane { format, width: 1, height: 1, stride: 8, scan0: 0 }, Palette::of(format), true).unwrap();
        world.images.insert(1, Image::of(sheet));
        let from_image = get_image_graphics_context(world.state(&mut memory), (GpImage(1), HandleOut::narrow(OUT)));
        if format.paints() {
            prop_assert_eq!(from_image, Ok(answer(Status::Ok)));
            prop_assert_eq!(world.graphics.get(&told(&memory)).map(Graphics::settings), Some(Graphics::on(Target::Image(1)).settings()));
        } else {
            prop_assert_eq!((from_image, told(&memory)), (Ok(answer(Status::OutOfMemory)), 0));
        }
        prop_assert_eq!(get_image_graphics_context(world.state(&mut memory), (GpImage(1), HandleOut::narrow(Va::new(1)))), Err(fault()));
    }
}
