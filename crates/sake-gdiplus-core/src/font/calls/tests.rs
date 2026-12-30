use crate::font::tables::use_cells;
use std::rc::Rc;

use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_gdiplus_rules::status::Status;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags, GpCollection, GpFamily, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::font::family::{Collection, Family};
use crate::font::machine::{Machine, Selected, same_name};
use crate::testing::{BASE, Mapped, PLACES, fault};

/// 族と集まりの表の持ち主。
#[derive(Default)]
pub(crate) struct World {
    made: u32,
    families: BTreeMap<u32, Family>,
    collections: BTreeMap<u32, Collection>,
    lent: BTreeMap<usize, u32>,
    installed: Option<u32>,
    files: Vec<FontFile>,
    unheld: bool,
    stopped: bool,
}

impl World {
    pub(crate) fn state<'a>(&'a mut self, memory: &'a mut Mapped) -> State<'a> {
        let tables = Tables { made: &mut self.made, families: &mut self.families, collections: &mut self.collections, lent: &mut self.lent, installed: &mut self.installed, code_page: CodePage::Western };
        State { running: !self.stopped, tables, listing: Listing { files: &self.files, unheld: self.unheld }, guest: memory.guest() }
    }
}

const OUT: Va = Va::new(BASE);
const NAME: Va = Va::new(BASE.wrapping_add(128));

fn ok(status: Status) -> Answer {
    answer(status)
}

fn machine() -> &'static Machine {
    Machine::of(CodePage::Western)
}

fn gothic() -> Rc<[u8]> {
    sake_testkit::machine_font("msgothic.ttc").unwrap().into()
}

pub(crate) fn terminated(units: &[u16]) -> Vec<u8> {
    units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn handle(memory: &Mapped) -> u32 {
    memory.read(BASE).unwrap()
}

fn delete_collection_at(world: &mut World, memory: &mut Mapped, collection: u32) -> Result<Answer, Halt> {
    memory.put_words(BASE.wrapping_add(128), &[collection]).unwrap();
    delete_collection(world.state(memory), (NAME,))
}

fn languages() -> impl Strategy<Value = u16> {
    prop_oneof![Just(0x409_u16), Just(0x411), Just(0), any::<u16>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 機械の族の寸法と名前は、表と同じ。借りて返しても機械の族は残る。
    #[test]
    fn a_machine_family_answers_from_the_table(chosen in any::<prop::sample::Index>(), language in languages(), style in 0..16_u32) {
        let listed = &machine().families[chosen.index(machine().families.len())];
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        memory.put(BASE.wrapping_add(128), &terminated(listed.titled(0x409))).unwrap();
        let found = create_family(world.state(&mut memory), (NAME, GpCollection(0), OUT)).unwrap();
        prop_assert_eq!((found.value, found.error), (Status::Ok.code(), Some(machine().opened)));
        let family = GpFamily(handle(&memory));
        prop_assert!(matches!(world.families.get(&family.0), Some(Family::Machine(one)) if one.names == listed.names));
        let cells = [get_cell_ascent, get_cell_descent, get_em_height, get_line_spacing];
        for (ask, value) in cells.into_iter().zip([listed.cells.ascent, listed.cells.descent, listed.cells.em, listed.cells.line]) {
            prop_assert_eq!(ask(world.state(&mut memory), (family, Flags(style), OUT)), Ok(ok(Status::Ok)));
            prop_assert_eq!(memory.read(BASE).unwrap() & 0xffff, u32::from(value));
        }
        prop_assert_eq!(is_style_available(world.state(&mut memory), (family, Flags(style), OUT)), Ok(ok(Status::Ok)));
        prop_assert_eq!(memory.read(BASE), Some(1));
        prop_assert_eq!(get_family_name(world.state(&mut memory), (family, NAME, LocaleNumber(u32::from(language)))), Ok(ok(Status::Ok)));
        let called = world.families.get(&family.0).unwrap().called(language);
        prop_assert_eq!(called, Some(listed.titled(language)));
        prop_assert_eq!(world.families.get(&family.0).unwrap().face(), (listed.face, listed.charset));
        prop_assert_eq!(use_cells(world.state(&mut memory).tables.families, family.0), Ok(Ok((listed.cells, None))));
        let written = terminated(listed.titled(language));
        prop_assert_eq!(memory.bytes(128, written.len()), Some(written.as_slice()));
        prop_assert_eq!(clone_family(world.state(&mut memory), (family, OUT)), Ok(ok(Status::Ok)));
        prop_assert_eq!(handle(&memory), family.0);
        prop_assert_eq!(delete_family(world.state(&mut memory), (family,)), Ok(ok(Status::Ok)));
        prop_assert!(world.families.contains_key(&family.0));
    }

    /// 共通の族は、初めの呼び出しだけが最後のエラーを変え、いつも同じポインタ。機械の集まりは消せない。
    #[test]
    fn a_shared_family_keeps_its_pointer(which in 0..3_usize, again in 1..4_usize) {
        let generics = [get_generic_sans_serif, get_generic_serif, get_generic_monospace];
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        let first = generics[which](world.state(&mut memory), (OUT,)).unwrap();
        prop_assert_eq!((first.value, first.error), (Status::Ok.code(), Some(machine().opened)));
        let family = handle(&memory);
        prop_assert_eq!(Some(family), world.lent.get(&machine().shared[which]).copied());
        for _ in 0..again {
            prop_assert_eq!(generics[which](world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
            prop_assert_eq!(handle(&memory), family);
        }
        prop_assert_eq!(world.state(&mut memory).tables.machine_family(machine().shared[which]), Ok(family));
        let shared = world.state(&mut memory).tables.installed_collection().unwrap();
        prop_assert_eq!(new_installed_collection(world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
        prop_assert_eq!((shared.0, shared.1), (handle(&memory), None));
        prop_assert_eq!(delete_collection_at(&mut world, &mut memory, shared.0), Err(Halt::Refused(GdiplusCase::InstalledCollection.into())));
    }

    /// 渡した書体の族は、借りが全て返るまで残る。ファイルから加えた族を初めて使うときだけ、最後のエラーを 0 にする。
    #[test]
    fn a_given_family_lasts_while_it_is_borrowed(clones in 0..4_u32, file in any::<bool>()) {
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        prop_assert_eq!(new_private_collection(world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
        let private = handle(&memory);
        world.state(&mut memory).tables.add_faces(private, &gothic(), file).unwrap();
        let given = world.collections.get(&private).unwrap().given.clone();
        prop_assert!(!given.is_empty());
        let same = world.state(&mut memory).tables.add_faces(private, &gothic(), file);
        prop_assert_eq!(same, Err(Halt::Refused(GdiplusCase::SameFamily.into())));
        let family = GpFamily(given[0]);
        let used = get_em_height(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
        prop_assert_eq!(used.error, file.then_some(WinError::SUCCESS));
        prop_assert_eq!(get_em_height(world.state(&mut memory), (family, Flags(0), OUT)), Ok(ok(Status::Ok)));
        for _ in 0..clones {
            prop_assert_eq!(world.state(&mut memory).tables.borrow(family.0), Ok(Ok(())));
        }
        prop_assert_eq!(delete_collection_at(&mut world, &mut memory, private), Ok(ok(Status::Ok)));
        prop_assert_eq!(memory.read(BASE.wrapping_add(128)), Some(0));
        for _ in 0..clones {
            prop_assert!(world.families.contains_key(&family.0));
            prop_assert_eq!(world.state(&mut memory).tables.give_back(family.0), Ok(Ok(())));
        }
        prop_assert!(!world.families.contains_key(&family.0));
        prop_assert_eq!(delete_family(world.state(&mut memory), (family,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
        prop_assert_eq!(world.state(&mut memory).tables.drop_collection(0), Ok(()));
        let gone = world.state(&mut memory).tables.drop_collection(private);
        prop_assert_eq!(gone, Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
    }

    /// NULL は断り、起きていなければ物を作らず、書けない出力先は access violation。
    /// メモリの書体は、集まりがあり、中身のポインタと正の大きさがあるときだけ読む。書体でないバイトは何も加えない。
    #[test]
    fn a_memory_font_needs_a_collection_and_a_positive_size(size in -4_i32..64, null in any::<bool>()) {
        let mut world = World::default();
        let mut memory = Mapped::new(&[0; PLACES]);
        prop_assert_eq!(private_add_memory_font(world.state(&mut memory), (GpCollection(0), NAME, DataLength(size.cast_unsigned()))), Ok(ok(Status::InvalidParameter)));
        new_private_collection(world.state(&mut memory), (OUT,)).unwrap();
        let collection = handle(&memory);
        let font = if null { Va::new(0) } else { NAME };
        let status = if null || size <= 0 { Status::InvalidParameter } else { Status::Ok };
        let before = world.families.len();
        prop_assert_eq!(private_add_memory_font(world.state(&mut memory), (GpCollection(collection), font, DataLength(size.cast_unsigned()))), Ok(ok(status)));
        prop_assert_eq!(world.families.len(), before);
    }

    #[test]
    fn pointers_are_checked(running in any::<bool>()) {
        let mut world = World { stopped: !running, ..World::default() };
        let mut memory = Mapped::new(&[0xff; PLACES]);
        let null = Va::new(0);
        let nothing = GpFamily(0);
        let invalid = Ok(ok(Status::InvalidParameter));
        prop_assert_eq!(clone_family(world.state(&mut memory), (nothing, OUT)), invalid);
        prop_assert_eq!(clone_family(world.state(&mut memory), (nothing, null)), invalid);
        prop_assert_eq!(delete_family(world.state(&mut memory), (nothing,)), invalid);
        prop_assert_eq!(get_cell_ascent(world.state(&mut memory), (nothing, Flags(0), null)), invalid);
        prop_assert_eq!(get_family_name(world.state(&mut memory), (nothing, OUT, LocaleNumber(0))), invalid);
        prop_assert_eq!(delete_collection(world.state(&mut memory), (null,)), invalid);
        prop_assert_eq!(get_family_count(world.state(&mut memory), (GpCollection(0), OUT)), invalid);
        prop_assert_eq!(get_family_list(world.state(&mut memory), (GpCollection(1), DataLength(1), null, OUT)), invalid);
        let refusal = if running { invalid } else { Ok(ok(Status::NotInitialized)) };
        prop_assert_eq!(create_family(world.state(&mut memory), (null, GpCollection(0), OUT)), refusal);
        prop_assert_eq!(new_installed_collection(world.state(&mut memory), (null,)), refusal);
        prop_assert_eq!(get_generic_serif(world.state(&mut memory), (null,)), refusal);
        let unwritable = if running { Err(fault()) } else { Ok(ok(Status::NotInitialized)) };
        prop_assert_eq!(new_private_collection(world.state(&mut memory), (Va::new(1),)), unwritable);
        prop_assert_eq!(world.made, 0);
        if running {
            prop_assert_eq!(new_private_collection(world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
            let private = handle(&memory);
            memory.put(BASE.wrapping_add(128), &terminated(&[0x41])).unwrap();
            let missing = create_family(world.state(&mut memory), (NAME, GpCollection(private), OUT));
            prop_assert_eq!((missing, handle(&memory)), (Ok(ok(Status::FontFamilyNotFound)), 0));
        }
    }

    /// 名前は大文字と小文字を区別しない。
    #[test]
    fn names_ignore_case(name in "[a-zA-Z ]{0,8}", other in "[a-zA-Z ]{0,8}") {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        prop_assert!(same_name(&units(&name), &units(&name.to_ascii_uppercase())));
        prop_assert_eq!(same_name(&units(&name), &units(&other)), name.eq_ignore_ascii_case(&other));
    }

    /// 測った名前・文字集合・太さと斜体の組だけが、選ぶ書体を持つ。
    #[test]
    fn only_measured_shapes_are_drawn(chosen in any::<prop::sample::Index>(), charset in any::<u8>(), weight in prop_oneof![Just(0_u32), Just(400), Just(700), any::<u32>()], italic in any::<bool>()) {
        let listed = &machine().families[chosen.index(machine().families.len())];
        let drawn = machine().drawn(listed.titled(0x409), charset, (weight, italic));
        let measured = [0, 1, 128].contains(&charset) && [(0, false), (400, false), (700, false), (400, true)].contains(&(weight, italic));
        prop_assert_eq!(matches!(drawn, Selected::Unmeasured), !measured);
    }

    /// 並びは、求める数までの、大文字にした名前の順。数は並びの長さと同じで、ファイルにある書体だけを並べることもできる。
    #[test]
    fn a_family_list_is_a_sorted_prefix(unheld in any::<bool>(), sought in -2..40_i32) {
        let mut world = World { unheld, files: vec![FontFile::parse(&gothic()).unwrap()], ..World::default() };
        let mut memory = Mapped::new(&[0; PLACES]);
        new_installed_collection(world.state(&mut memory), (OUT,)).unwrap();
        let installed = GpCollection(handle(&memory));
        prop_assert_eq!(get_family_count(world.state(&mut memory), (installed, OUT)), Ok(ok(Status::Ok)));
        let count = usize::try_from(handle(&memory)).unwrap();
        let listing = Listing { files: &world.files, unheld };
        let expected = machine().families.iter().filter(|listed| listing.shows(listed.titled(0x409))).count();
        prop_assert_eq!(count, expected);
        let room = usize::try_from(sought.max(0)).unwrap().min(count);
        prop_assume!(room.wrapping_mul(4) <= 128);
        let listed = get_family_list(world.state(&mut memory), (installed, DataLength(sought.cast_unsigned()), NAME, OUT));
        prop_assert_eq!(listed, Ok(ok(Status::Ok)));
        prop_assert_eq!(usize::try_from(handle(&memory)).unwrap(), room);
        let mut names = Vec::new();
        for at in 0..room {
            let family = memory.read(BASE.wrapping_add(128).wrapping_add(u32::try_from(at).unwrap().wrapping_mul(4))).unwrap();
            let Some(Family::Machine(one)) = world.families.get(&family) else { return Err(TestCaseError::fail("not a family")) };
            names.push(one.titled(0).iter().map(|unit| sake_kernel32_core::ctype::upper(*unit)).collect::<Vec<u16>>());
        }
        prop_assert!(names.is_sorted());
    }
}
