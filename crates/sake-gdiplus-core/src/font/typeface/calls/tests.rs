use proptest::prelude::*;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::page::Length;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{EnumNumber, Flags, GpFamily, GpFont, GpGraphics};
use sake_winapi::device::DeviceContexts;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::font::family::{Collection, Family};
use crate::font::machine::Machine;
use crate::testing::{BASE, Mapped, PLACES, fault};

/// DC の一覧だけがある GDI。0x10 は DC、0x20 は他の物。
pub(crate) struct Dcs;

impl DeviceContexts for Dcs {
    fn is_dc(&self, handle: u32) -> Option<bool> {
        match handle {
            0x10 => Some(true),
            0x20 => Some(false),
            _ => None,
        }
    }

    fn chosen_font(&self, handle: u32) -> Option<sake_winapi::device::ChosenFont> {
        let mut logfont = [0; 60];
        logfont[..4].copy_from_slice(&(-16_i32).to_le_bytes());
        logfont[23] = 1;
        logfont[28..37].copy_from_slice(b"MS Gothic");
        [0x10, 0x11].contains(&handle).then_some(sake_winapi::device::ChosenFont { logfont, wide_face: None, plain: handle == 0x10 })
    }

    fn program_clip(&self, _: u32) -> Option<Vec<[i64; 4]>> {
        None
    }
}

/// フォントの関数が借りる表の持ち主。
#[derive(Default)]
pub(crate) struct World {
    pub(crate) made: u32,
    pub(crate) families: BTreeMap<u32, Family>,
    pub(crate) collections: BTreeMap<u32, Collection>,
    pub(crate) lent: BTreeMap<usize, u32>,
    pub(crate) installed: Option<u32>,
    pub(crate) fonts: BTreeMap<u32, Font>,
    pub(crate) graphics: BTreeMap<u32, Graphics>,
    pub(crate) stopped: bool,
}

impl World {
    pub(crate) fn state<'a>(&'a mut self, memory: &'a mut Mapped) -> State<'a> {
        let tables = Tables { made: &mut self.made, families: &mut self.families, collections: &mut self.collections, lent: &mut self.lent, installed: &mut self.installed, code_page: CodePage::Western };
        State { running: !self.stopped, tables, fonts: &mut self.fonts, graphics: &self.graphics, dcs: &Dcs, guest: memory.guest() }
    }

    /// 機械の族 `index` のポインタ。
    pub(crate) fn family(&mut self, memory: &mut Mapped, index: usize) -> u32 {
        self.state(memory).tables.machine_family(index).unwrap()
    }
}

pub(crate) const OUT: Va = Va::new(BASE);

pub(crate) fn handle(memory: &Mapped) -> u32 {
    memory.read(BASE).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 作ったフォントは、与えた値と族の寸法から答える。写しも同じで、消した後は知らないポインタ。
    #[test]
    fn a_font_answers_what_it_was_made_with(chosen in any::<prop::sample::Index>(), size in prop_oneof![0.0f32..500.0, -5.0f32..5.0], style in 0..16_u32, unit in 0..9_u32, dpi in 1.0f32..600.0) {
        let machine = Machine::of(CodePage::Western);
        let index = chosen.index(machine.families.len());
        let listed = &machine.families[index];
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        let family = world.family(&mut memory, index);
        let size = Real::from_bits(size.to_bits());
        let made = create_font(world.state(&mut memory), (GpFamily(family), size, Flags(style), EnumNumber(unit), OUT)).unwrap();
        if Font::of(family, size, style, unit).is_none() {
            prop_assert_eq!(made, answer(Status::InvalidParameter));
            return Ok(());
        }
        prop_assert_eq!(made, answer(Status::Ok));
        let font = GpFont(handle(&memory));
        prop_assert_eq!(clone_font(world.state(&mut memory), (font, OUT)), Ok(answer(Status::Ok)));
        let copy = GpFont(handle(&memory));
        prop_assert_ne!(copy.0, font.0);
        type Ask = fn(State<'_>, (GpFont, Va)) -> Result<Answer, Halt>;
        let asks: [(Ask, u32); 4] = [(get_family, family), (get_font_size, size.bits()), (get_font_style, style), (get_font_unit, unit)];
        for (ask, value) in asks {
            prop_assert_eq!(ask(world.state(&mut memory), (copy, OUT)), Ok(answer(Status::Ok)));
            prop_assert_eq!(handle(&memory), value);
        }
        let length = Length { value: size, unit };
        let given = length.pixels(Real::from_bits(dpi.to_bits()));
        let pixels = match given {
            Some(pixels) => pixels,
            None => size,
        };
        prop_assert_eq!(get_font_height_given_dpi(world.state(&mut memory), (font, Real::from_bits(dpi.to_bits()), OUT)), Ok(answer(Status::Ok)));
        prop_assert_eq!(handle(&memory), listed.cells.height(pixels).bits());
        let height = get_font_height(world.state(&mut memory), (font, GpGraphics(0), OUT));
        if length.per_inch().is_none() {
            prop_assert_eq!(height, Ok(answer(Status::Ok)));
            prop_assert_eq!(handle(&memory), listed.cells.height(length.sized(Real::ONE)).bits());
        } else {
            prop_assert_eq!(height, Err(Halt::Refused(GdiplusCase::NullGraphics.into())));
        }
        prop_assert_eq!(delete_font(world.state(&mut memory), (font,)), Ok(answer(Status::Ok)));
        prop_assert_eq!(delete_font(world.state(&mut memory), (font,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
    }

    /// NULL は断り、起きていなければ物を作らず、書けない出力先は access violation。
    #[test]
    fn font_pointers_are_checked(running in any::<bool>()) {
        let mut world = World { stopped: !running, ..World::default() };
        let mut memory = Mapped::new(&[0; PLACES]);
        let null = Va::new(0);
        let nothing = GpFont(0);
        let invalid = Ok(answer(Status::InvalidParameter));
        prop_assert_eq!(clone_font(world.state(&mut memory), (nothing, OUT)), invalid);
        prop_assert_eq!(delete_font(world.state(&mut memory), (nothing,)), invalid);
        prop_assert_eq!(get_family(world.state(&mut memory), (nothing, OUT)), invalid);
        prop_assert_eq!(get_font_height(world.state(&mut memory), (nothing, GpGraphics(0), null)), invalid);
        let refusal = if running { invalid } else { Ok(answer(Status::NotInitialized)) };
        prop_assert_eq!(create_font(world.state(&mut memory), (GpFamily(1), Real::ONE, Flags(0), EnumNumber(0), null)), refusal);
        if running {
            let family = world.family(&mut memory, 0);
            let unwritable = create_font(world.state(&mut memory), (GpFamily(family), Real::ONE, Flags(0), EnumNumber(0), Va::new(1)));
            prop_assert_eq!(unwritable, Err(fault()));
            prop_assert!(world.fonts.is_empty());
        }
    }
}
