//! 文字の並べ方の関数の性質: 替えた値が読み返せること、拒んだ呼び出しが何も変えないこと、引数の確かめの順。

use proptest::prelude::*;
use sake_gdiplus_rules::format::{LAST_ALIGN, LAST_HOTKEY, LAST_TRIMMING, MOST_RANGES, numbered};
use sake_vector::real::Real;
use sake_winapi::args::EnumNumber;

use super::*;
use sake_winapi::portable::HandleOut;
use crate::testing::{BASE, Mapped, PLACES};

/// 一つの並べ方を持つ状態を作り、試験の間じゅう持つ。
struct World {
    made: u32,
    formats: BTreeMap<u32, Format>,
    generics: BTreeMap<Generic, u32>,
    memory: Mapped,
}

impl World {
    fn new() -> Self {
        Self { made: 0, formats: BTreeMap::new(), generics: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, formats: &mut self.formats, generics: &mut self.generics, guest: self.memory.guest() }
    }

    fn word(&self, at: u32) -> u32 {
        self.memory.read(at).unwrap_or(0xdead_beef)
    }

    fn created(&mut self, flags: u32) -> GpFormat {
        let answer = create_string_format(self.state(true), (Flags(flags), LocaleNumber(0), HandleOut::narrow(Va::new(BASE))));
        assert_eq!(answer, Ok(status(Status::Ok)));
        GpFormat(self.word(BASE))
    }

    fn put(&mut self, at: u32, words: &[u32]) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.memory.put(at, &bytes).unwrap_or_default();
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn refusal(case: GdiplusCase) -> Halt {
    Halt::Refused(case.into())
}

const OUT: u32 = BASE + 4;
const ARRAY: u32 = BASE + 64;

type Setter = fn(State<'_>, (GpFormat, EnumNumber)) -> Result<Answer, Halt>;
type Getter = fn(State<'_>, (GpFormat, Va)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_numbered_setting_is_read_back_or_refused(flags: u32, value in prop_oneof![0_u32..8, any::<u32>()], old in 0_u32..3) {
        let pairs: [(Setter, Getter, sake_gdiplus_rules::format::Last, bool); 4] = [
            (set_string_format_align, get_string_format_align, LAST_ALIGN, false),
            (set_string_format_line_align, get_string_format_line_align, LAST_ALIGN, false),
            (set_string_format_hotkey_prefix, get_string_format_hotkey_prefix, LAST_HOTKEY, true),
            (set_string_format_trimming, get_string_format_trimming, LAST_TRIMMING, true),
        ];
        for (set, get, last, checks_before_the_format) in pairs {
            let mut world = World::new();
            let format = world.created(flags);
            prop_assert_eq!(set(world.state(true), (format, EnumNumber(old))), Ok(status(numbered(old, last).err().unwrap_or(Status::Ok))));
            prop_assert_eq!(get(world.state(true), (format, Va::new(OUT))), Ok(status(Status::Ok)));
            let before = world.word(OUT);
            let answered = set(world.state(true), (format, EnumNumber(value)));
            prop_assert_eq!(answered, Ok(status(numbered(value, last).err().unwrap_or(Status::Ok))));
            prop_assert_eq!(get(world.state(true), (format, Va::new(OUT))), Ok(status(Status::Ok)));
            prop_assert_eq!(world.word(OUT), numbered(value, last).unwrap_or(before));
            prop_assert_eq!(get(world.state(true), (format, Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(true), (GpFormat(0), Va::new(OUT))), Err(refusal(GdiplusCase::NullFormat)));
            prop_assert_eq!(get(world.state(true), (GpFormat(0), Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(true), (GpFormat(4), Va::new(OUT))), Err(refusal(GdiplusCase::UnknownObject)));
            let null = set(world.state(true), (GpFormat(0), EnumNumber(value)));
            match numbered(value, last) {
                Err(refused) if checks_before_the_format => prop_assert_eq!(null, Ok(status(refused))),
                _ => prop_assert_eq!(null, Err(refusal(GdiplusCase::NullFormat))),
            }
        }
    }

    #[test]
    fn flags_and_digits_are_kept_as_given(flags: u32, language: u32, substitute: u32, targets in prop::array::uniform2(any::<bool>())) {
        let mut world = World::new();
        let format = world.created(0);
        prop_assert_eq!(set_string_format_flags(world.state(true), (format, Flags(flags))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_string_format_flags(world.state(true), (format, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), flags);
        let set = set_string_format_digit_substitution(world.state(true), (format, LocaleNumber(language), EnumNumber(substitute)));
        prop_assert_eq!(set, Ok(status(Status::Ok)));
        world.put(ARRAY, &[0xffff_ffff, 0xffff_ffff]);
        let [first, second] = targets;
        let at = |wanted: bool, at: u32| Va::new(if wanted { at } else { 0 });
        let got = get_string_format_digit_substitution(world.state(true), (format, at(first, ARRAY), at(second, ARRAY.wrapping_add(4))));
        prop_assert_eq!(got, Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(ARRAY), if first { 0xffff_0000 | (language & 0xffff) } else { 0xffff_ffff });
        prop_assert_eq!(world.word(ARRAY.wrapping_add(4)), if second { substitute } else { 0xffff_ffff });
        prop_assert_eq!(set_string_format_flags(world.state(true), (GpFormat(0), Flags(flags))), Err(refusal(GdiplusCase::NullFormat)));
    }

    #[test]
    fn tab_stops_are_read_back_up_to_the_room(
        stops in prop::collection::vec(0.0_f32..100.0, 0..6),
        first in 0.0_f32..100.0,
        room in -2_i32..8,
    ) {
        let mut world = World::new();
        let format = world.created(0);
        let words: Vec<u32> = stops.iter().map(|stop| stop.to_bits()).collect();
        world.put(ARRAY, &words);
        let count = DataLength(u32::try_from(stops.len()).unwrap_or(0));
        let set = set_string_format_tab_stops(world.state(true), (format, Real::from_bits(first.to_bits()), count, Va::new(ARRAY)));
        prop_assert_eq!(set, Ok(status(Status::Ok)));
        let held = world.formats.get(&format.0).map(|format| format.stops.iter().map(|stop| stop.bits()).collect::<Vec<_>>());
        let expected = if stops.is_empty() { Vec::new() } else { words.clone() };
        prop_assert_eq!(held, Some(expected.clone()));
        prop_assert_eq!(get_string_format_tab_stop_count(world.state(true), (format, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), u32::try_from(expected.len()).unwrap_or(0));
        world.put(ARRAY, &[7; 8]);
        let got = get_string_format_tab_stops(world.state(true), (format, DataLength(room.cast_unsigned()), Va::new(OUT), Va::new(ARRAY)));
        if room < 0 {
            prop_assert_eq!(got, Err(refusal(GdiplusCase::NegativeStops)));
        } else {
            prop_assert_eq!(got, Ok(status(Status::Ok)));
            let written = expected.len().min(usize::try_from(room).unwrap_or(0));
            for index in 0..8_u32 {
                let at = usize::try_from(index).unwrap_or(0);
                let value = if at < written { expected.get(at).copied().unwrap_or(0) } else { 7 };
                prop_assert_eq!(world.word(ARRAY.saturating_add(index.saturating_mul(4))), value);
            }
        }
        let null = get_string_format_tab_stops(world.state(true), (format, DataLength(1), Va::new(0), Va::new(ARRAY)));
        prop_assert_eq!(null, Ok(status(Status::InvalidParameter)));
        let null = set_string_format_tab_stops(world.state(true), (format, Real::from_bits(0), count, Va::new(0)));
        prop_assert_eq!(null, Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn measurable_ranges_are_counted(count in prop_oneof![-3_i32..6, Just(MOST_RANGES), Just(MOST_RANGES + 1)], words in prop::collection::vec(any::<u32>(), 12)) {
        let mut world = World::new();
        let format = world.created(0);
        world.put(ARRAY, &words);
        let set = set_string_format_measurable_character_ranges(world.state(true), (format, DataLength(count.cast_unsigned()), Va::new(ARRAY)));
        let kept = usize::try_from(count).unwrap_or(0);
        prop_assert_eq!(counted(DataLength(count.cast_unsigned())), kept);
        if count > MOST_RANGES {
            prop_assert_eq!(set, Ok(status(Status::ValueOverflow)));
        } else if kept > words.len() / 2 {
            prop_assert!(matches!(set, Err(Halt::Fault(_))) || kept.saturating_mul(8) <= PLACES.saturating_sub(64));
        } else {
            prop_assert_eq!(set, Ok(status(Status::Ok)));
            let expected: Vec<[i32; 2]> = words.chunks(2).take(kept).map(|pair| [pair[0].cast_signed(), pair[1].cast_signed()]).collect();
            prop_assert_eq!(world.formats.get(&format.0).map(|format| format.ranges.clone()), Some(expected));
            let got = get_string_format_measurable_character_range_count(world.state(true), (format, Va::new(OUT)));
            prop_assert_eq!(got, Ok(status(Status::Ok)));
            prop_assert_eq!(world.word(OUT), u32::try_from(kept).unwrap_or(0));
        }
        let null = get_string_format_measurable_character_range_count(world.state(true), (GpFormat(0), Va::new(OUT)));
        prop_assert_eq!(null, Ok(status(Status::InvalidParameter)));
        let null = set_string_format_measurable_character_ranges(world.state(true), (GpFormat(0), DataLength(1), Va::new(ARRAY)));
        prop_assert_eq!(null, Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn shared_formats_keep_one_pointer(running: bool, typographic: bool, flags: u32) {
        let mut world = World::new();
        let generic = if typographic { string_format_get_generic_typographic } else { string_format_get_generic_default };
        prop_assert_eq!(generic(world.state(running), (HandleOut::narrow(Va::new(0)),)), Ok(status(Status::InvalidParameter)));
        if !running {
            prop_assert_eq!(generic(world.state(false), (HandleOut::narrow(Va::new(OUT)),)), Err(refusal(GdiplusCase::StoppedGeneric)));
            return Ok(());
        }
        prop_assert_eq!(generic(world.state(true), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::Ok)));
        let shared = GpFormat(world.word(OUT));
        prop_assert_eq!(set_string_format_flags(world.state(true), (shared, Flags(flags))), Ok(status(Status::Ok)));
        prop_assert_eq!(delete_string_format(world.state(true), (shared,)), Ok(status(Status::Ok)));
        prop_assert_eq!(generic(world.state(true), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), shared.0);
        prop_assert_eq!(world.formats.get(&shared.0).map(|format| format.flags), Some(flags));
        prop_assert_eq!(clone_string_format(world.state(true), (shared, HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::Ok)));
        let copy = GpFormat(world.word(OUT));
        prop_assert!(copy != shared);
        prop_assert_eq!(world.formats.get(&copy.0), world.formats.get(&shared.0));
        prop_assert_eq!(delete_string_format(world.state(true), (copy,)), Ok(status(Status::Ok)));
        prop_assert_eq!(delete_string_format(world.state(true), (copy,)), Err(refusal(GdiplusCase::UnknownObject)));
    }

    #[test]
    fn creating_and_copying_check_their_arguments(running: bool, flags: u32) {
        let mut world = World::new();
        let made = create_string_format(world.state(running), (Flags(flags), LocaleNumber(1), HandleOut::narrow(Va::new(0))));
        prop_assert_eq!(made, Ok(status(if running { Status::InvalidParameter } else { Status::NotInitialized })));
        prop_assert!(world.formats.is_empty());
        prop_assert_eq!(clone_string_format(world.state(running), (GpFormat(0), HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_string_format(world.state(running), (GpFormat(0), HandleOut::narrow(Va::new(OUT)))), Err(refusal(GdiplusCase::NullFormat)));
        prop_assert_eq!(delete_string_format(world.state(running), (GpFormat(0),)), Ok(status(Status::InvalidParameter)));
        let format = world.created(flags);
        prop_assert_eq!(world.formats.get(&format.0), Some(&Format::new(flags)));
    }
}
