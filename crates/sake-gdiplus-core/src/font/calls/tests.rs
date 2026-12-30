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
use crate::font::family::Family;
use crate::font::machine::Machine;
use crate::testing::{BASE, Mapped, PLACES, fault};

/// 族と集まりの表の持ち主。
#[derive(Default)]
struct World {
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
    fn state<'a>(&'a mut self, memory: &'a mut Mapped) -> State<'a> {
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

fn text(units: &[u16]) -> Vec<u8> {
    units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn handle(memory: &Mapped) -> u32 {
    memory.read(BASE).unwrap()
}

/// 族の寸法の問い合わせと名前は、機械の書体の表と同じ。
#[test]
fn families_match_the_table() {
    let mut world = World::default();
    let mut memory = Mapped::new(&[0; PLACES]);
    for (index, listed) in machine().families.iter().enumerate() {
        memory.put(BASE.wrapping_add(128), &text(listed.titled(0x409))).unwrap();
        let found = create_family(world.state(&mut memory), (NAME, GpCollection(0), OUT)).unwrap();
        assert_eq!(found.value, Status::Ok.code());
        let family = GpFamily(handle(&memory));
        assert!(matches!(world.families.get(&family.0), Some(Family::Machine(one)) if one.names == listed.names), "{index}");
        let ascent = get_cell_ascent(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
        assert_eq!((ascent, memory.read(BASE).unwrap() & 0xffff), (ok(Status::Ok), u32::from(listed.cells.ascent)));
        get_cell_descent(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
        assert_eq!(memory.read(BASE).unwrap() & 0xffff, u32::from(listed.cells.descent));
        get_em_height(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
        assert_eq!(memory.read(BASE).unwrap() & 0xffff, u32::from(listed.cells.em));
        get_line_spacing(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
        assert_eq!(memory.read(BASE).unwrap() & 0xffff, u32::from(listed.cells.line));
        assert_eq!(is_style_available(world.state(&mut memory), (family, Flags(1), OUT)), Ok(ok(Status::Ok)));
        assert_eq!(memory.read(BASE), Some(1));
        assert_eq!(get_family_name(world.state(&mut memory), (family, NAME, LocaleNumber(0x409))), Ok(ok(Status::Ok)));
        let written = text(listed.titled(0x409));
        assert_eq!(memory.bytes(128, written.len()), Some(written.as_slice()));
        assert_eq!(clone_family(world.state(&mut memory), (family, OUT)), Ok(ok(Status::Ok)));
        assert_eq!(handle(&memory), family.0);
        assert_eq!(delete_family(world.state(&mut memory), (family,)), Ok(ok(Status::Ok)));
        assert!(world.families.contains_key(&family.0));
    }
    for (generic, shared) in [get_generic_sans_serif, get_generic_serif, get_generic_monospace].into_iter().zip(machine().shared) {
        assert_eq!(generic(world.state(&mut memory), (OUT,)).unwrap().value, Status::Ok.code());
        assert_eq!(Some(handle(&memory)), world.lent.get(&shared).copied());
    }
}

#[test]
fn only_the_first_use_sets_the_last_error() {
    let mut world = World::default();
    let mut memory = Mapped::new(&[0; PLACES]);
    let first = new_installed_collection(world.state(&mut memory), (OUT,)).unwrap();
    assert_eq!((first.value, first.error), (Status::Ok.code(), Some(machine().opened)));
    let collection = handle(&memory);
    assert_eq!(new_installed_collection(world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
    assert_eq!(handle(&memory), collection);
    assert_eq!(delete_collection_at(&mut world, &mut memory, collection), Err(Halt::Refused(GdiplusCase::InstalledCollection.into())));

    assert_eq!(new_private_collection(world.state(&mut memory), (OUT,)), Ok(ok(Status::Ok)));
    let private = handle(&memory);
    world.state(&mut memory).tables.add_faces(private, &gothic(), true).unwrap();
    let family = GpFamily(world.collections.get(&private).unwrap().given[0]);
    let used = get_em_height(world.state(&mut memory), (family, Flags(0), OUT)).unwrap();
    assert_eq!(used.error, Some(WinError::SUCCESS));
    assert_eq!(get_em_height(world.state(&mut memory), (family, Flags(0), OUT)), Ok(ok(Status::Ok)));
}

fn delete_collection_at(world: &mut World, memory: &mut Mapped, collection: u32) -> Result<Answer, Halt> {
    memory.put_words(BASE.wrapping_add(128), &[collection]).unwrap();
    delete_collection(world.state(memory), (NAME,))
}

#[test]
fn a_given_family_lasts_while_it_is_borrowed() {
    let mut world = World::default();
    let mut memory = Mapped::new(&[0; PLACES]);
    new_private_collection(world.state(&mut memory), (OUT,)).unwrap();
    let private = handle(&memory);
    world.state(&mut memory).tables.add_faces(private, &gothic(), false).unwrap();
    let given = world.collections.get(&private).unwrap().given.clone();
    assert!(!given.is_empty());
    assert_eq!(world.state(&mut memory).tables.add_faces(private, &gothic(), false), Err(Halt::Refused(GdiplusCase::SameFamily.into())));
    let family = GpFamily(given[0]);
    assert_eq!(clone_family(world.state(&mut memory), (family, OUT)), Ok(ok(Status::Ok)));
    assert_eq!(delete_collection_at(&mut world, &mut memory, private), Ok(ok(Status::Ok)));
    assert_eq!(memory.read(BASE.wrapping_add(128)), Some(0));
    assert!(world.families.contains_key(&family.0));
    assert_eq!(delete_family(world.state(&mut memory), (family,)), Ok(ok(Status::Ok)));
    assert!(world.families.is_empty());
    assert_eq!(delete_family(world.state(&mut memory), (family,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
}

#[test]
fn unwritable_places_fault_and_null_pointers_are_refused() {
    let mut world = World::default();
    let mut memory = Mapped::new(&[0; PLACES]);
    let null = Va::new(0);
    let nothing = GpFamily(0);
    let invalid = Ok(ok(Status::InvalidParameter));
    assert_eq!(clone_family(world.state(&mut memory), (nothing, OUT)), invalid);
    assert_eq!(clone_family(world.state(&mut memory), (nothing, null)), invalid);
    assert_eq!(delete_family(world.state(&mut memory), (nothing,)), invalid);
    assert_eq!(get_cell_ascent(world.state(&mut memory), (nothing, Flags(0), null)), invalid);
    assert_eq!(get_family_name(world.state(&mut memory), (nothing, OUT, LocaleNumber(0))), invalid);
    assert_eq!(delete_collection(world.state(&mut memory), (null,)), invalid);
    assert_eq!(get_family_count(world.state(&mut memory), (GpCollection(0), OUT)), invalid);
    assert_eq!(get_family_list(world.state(&mut memory), (GpCollection(1), DataLength(1), null, OUT)), invalid);
    assert_eq!(create_family(world.state(&mut memory), (null, GpCollection(0), OUT)), invalid);
    assert_eq!(new_installed_collection(world.state(&mut memory), (null,)), invalid);
    assert_eq!(get_generic_serif(world.state(&mut memory), (null,)), invalid);
    assert_eq!(new_private_collection(world.state(&mut memory), (Va::new(1),)), Err(fault()));
    assert_eq!(world.made, 0);
    world.stopped = true;
    let asleep = Ok(ok(Status::NotInitialized));
    assert_eq!(new_private_collection(world.state(&mut memory), (OUT,)), asleep);
    assert_eq!(new_installed_collection(world.state(&mut memory), (OUT,)), asleep);
    assert_eq!(get_generic_serif(world.state(&mut memory), (OUT,)), asleep);
}

#[test]
fn a_missing_name_writes_null() {
    let mut world = World::default();
    let mut memory = Mapped::new(&[0xff; PLACES]);
    new_private_collection(world.state(&mut memory), (OUT,)).unwrap();
    let private = handle(&memory);
    memory.put(BASE.wrapping_add(128), &text(&[0x41])).unwrap();
    let missing = create_family(world.state(&mut memory), (NAME, GpCollection(private), OUT));
    assert_eq!((missing, handle(&memory)), (Ok(ok(Status::FontFamilyNotFound)), 0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 並びは、求める数までの、大文字にした名前の順。数は並びの長さと同じで、ファイルにある書体だけを並べることもできる。
    #[test]
    fn a_family_list_is_a_sorted_prefix(unheld in any::<bool>(), sought in -2..40_i32) {
        let mut world = World { unheld, files: vec![FontFile::parse(&gothic()).unwrap()], ..World::default() };
        let mut memory = Mapped::new(&[0; PLACES]);
        new_installed_collection(world.state(&mut memory), (OUT,)).unwrap();
        let installed = GpCollection(handle(&memory));
        get_family_count(world.state(&mut memory), (installed, OUT)).unwrap();
        let count = usize::try_from(handle(&memory)).unwrap();
        let files = &world.files;
        let expected = machine().families.iter().filter(|listed| unheld || files.iter().any(|file| file.faces.iter().any(|face| face.english == listed.titled(0x409)))).count();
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
