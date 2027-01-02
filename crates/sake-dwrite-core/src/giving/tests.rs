
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::portable::Portable as _;
use sake_winapi::word::Word;

use super::*;
use sake_winapi::args::{DataLength, EnumNumber, Index};
use sake_winapi::guest::Va;

use super::calls::*;
use super::faces::{FamilyNamesOfFace, NamesOfFace};
use super::factory::FaceOfFiles;
use crate::collections::{Model, rows};
use crate::fonts::{FontRow, texts};
use crate::fonts::WESTERN;

const OUT: u32 = 0x2000;
const FACE: u32 = 0x2100;

/// 集まり 1、家族 2、書体 3、実体 6、番地 [`FACE`] の実体を持つ表。
struct Held {
    row: &'static FamilyRow,
    look: Look,
}

const HOME: Home = Home { collection: 1, family: 2 };

impl collections::Table for Held {
    fn collection(&self, this: ComObject) -> Option<(Model, bool)> {
        collections::tests::Held(self.look).collection(this)
    }

    fn font(&self, _: ComObject) -> Option<Look> {
        None
    }

    fn face(&self, ComObject(this): ComObject) -> Option<Look> {
        (this == 6).then_some(self.look)
    }

    fn face_type(&self, this: ComObject) -> Option<u32> {
        self.face(this).map(|look| look.row.kind)
    }
}

impl Table for Held {
    fn family(&self, ComObject(this): ComObject) -> Option<(&'static FamilyRow, Home)> {
        (this == 2).then_some((self.row, HOME))
    }

    fn listed(&self, ComObject(this): ComObject) -> Option<(Home, Vec<Look>)> {
        (this == 2).then(|| (HOME, self.row.fonts.iter().map(|row| Look { row, added: 0 }).collect()))
    }

    fn font_in(&self, ComObject(this): ComObject) -> Option<(Look, Home)> {
        (this == 3).then_some((self.look, HOME))
    }

    fn face_key(&self, face: u32) -> Option<FaceKey> {
        (face == FACE).then_some(self.look.key())
    }

    fn face_file(&self, ComObject(this): ComObject) -> Option<u32> {
        (this == 4).then_some(5)
    }

    fn holds_file(&self, ComObject(this): ComObject) -> bool {
        this == 5
    }

    fn holds_factory(&self, ComObject(this): ComObject) -> bool {
        this == 7
    }

    fn file_row(&self, ComObject(this): ComObject) -> Option<&'static FontRow> {
        (this == 5).then_some(self.look.row)
    }
}

fn held(at: usize) -> Held {
    let row = &rows(&WESTERN, Model::Shapes, false)[at];
    Held { row, look: Look { row: row.fonts[0], added: 0 } }
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 0x200).map(|at| (at, 0xAA)).collect()
}

fn givers<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Givers<'a> {
    Givers { table, guest: Guest::sole(memory), machine: &WESTERN }
}

fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

fn chosen<M: Gives>(table: &Held, args: M::Args) -> Result<(Option<Wanted>, u32), Halt> {
    let mut memory = memory();
    Ok(match M::choose(&mut givers(table, &mut memory), args)? {
        Choice::Give(wanted, _) => (Some(wanted), S_OK),
        Choice::Refuse(result) => (None, result),
    })
}

fn families() -> usize {
    rows(&WESTERN, Model::Shapes, false).len()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_family_is_given_by_its_index(index in 0_u32..600) {
        let table = held(0);
        let (wanted, result) = chosen::<FamilyOfCollection>(&table, (ComObject(1), Index(index), out())).unwrap();
        let row = usize::try_from(index).ok().and_then(|index| rows(&WESTERN, Model::Shapes, false).get(index));
        prop_assert_eq!(wanted, row.map(|row| Wanted::Family { collection: 1, row }));
        prop_assert_eq!(result, if row.is_some() { S_OK } else { E_FAIL });
        prop_assert!(chosen::<FamilyOfCollection>(&table, (ComObject(2), Index(index), out())).is_err());
    }

    #[test]
    fn a_face_finds_its_font(at in any::<prop::sample::Index>()) {
        let table = held(at.index(families()));
        let (wanted, _) = chosen::<FontOfFace>(&table, (ComObject(1), Va::new(FACE), out())).unwrap();
        let found = matches!(wanted, Some(Wanted::Found { collection: 1, look, .. }) if look.key() == table.look.key());
        prop_assert!(found);
        prop_assert!(chosen::<FontOfFace>(&table, (ComObject(1), Va::new(FACE + 4), out())).is_err());
    }

    #[test]
    fn a_list_gives_its_collection_and_fonts(at in any::<prop::sample::Index>(), index in 0_u32..40) {
        let table = held(at.index(families()));
        let fonts = table.row.fonts.len();
        let mut memory = memory();
        let count = Answer::new(u32::try_from(fonts).unwrap());
        prop_assert_eq!(get_font_count(givers(&table, &mut memory), (ComObject(2),)), Ok(count));
        prop_assert!(get_font_count(givers(&table, &mut memory), (ComObject(1),)).is_err());
        let (collection, _) = chosen::<CollectionOfList>(&table, (ComObject(2), out())).unwrap();
        prop_assert_eq!(collection, Some(Wanted::Held(1)));
        let (font, _) = chosen::<FontOfList>(&table, (ComObject(2), Index(index), out())).unwrap();
        prop_assert_eq!(font.is_some(), usize::try_from(index).unwrap() < fonts);
    }

    #[test]
    fn a_face_gives_its_names(at in any::<prop::sample::Index>()) {
        let table = held(at.index(families()));
        let (names, _) = chosen::<NamesOfFace>(&table, (ComObject(6), out())).unwrap();
        prop_assert_eq!(names, Some(Wanted::Strings(table.look.names())));
        let (family, _) = chosen::<FamilyNamesOfFace>(&table, (ComObject(6), out())).unwrap();
        prop_assert!(matches!(family, Some(Wanted::Strings(texts)) if !texts.is_empty()));
        prop_assert!(chosen::<NamesOfFace>(&table, (ComObject(3), out())).is_err());
        prop_assert!(chosen::<FamilyNamesOfFace>(&table, (ComObject(3), out())).is_err());
    }

    #[test]
    fn a_face_and_its_file_are_given(at in any::<prop::sample::Index>(), count in 0_u32..4, this in 0_u32..7) {
        let table = held(at.index(families()));
        let (face, _) = chosen::<FaceOfFont>(&table, (ComObject(3), out())).unwrap();
        prop_assert_eq!(face, Some(Wanted::Face { collection: HOME.collection, look: table.look }));
        prop_assert_eq!(chosen::<FaceOfFont>(&table, (ComObject(this), out())).is_ok(), this == 3);
        prop_assert_eq!(chosen::<LoaderOfFile>(&table, (ComObject(this), out())).is_ok(), this == 5);
        let mut memory = memory();
        let (at_count, files) = (Va::new(OUT + 8), out());
        givers(&table, &mut memory).guest.write(at_count, &count.to_le_bytes()).unwrap();
        let chosen_files = FilesOfFace::choose(&mut givers(&table, &mut memory), (ComObject(4), at_count, files)).unwrap();
        match chosen_files {
            Choice::Give(wanted, _) => prop_assert!(count == 1 && wanted == Wanted::Held(5)),
            Choice::Refuse(result) => prop_assert!(count != 1 && result == 0x8007_0057),
        }
        let none = FilesOfFace::choose(&mut givers(&table, &mut memory), (ComObject(4), Va::new(0), files)).unwrap();
        prop_assert!(matches!(none, Choice::Refuse(0x8007_0057)));
        prop_assert!(FilesOfFace::choose(&mut givers(&table, &mut memory), (ComObject(this), at_count, files)).is_ok() == (this == 4));
    }

    #[test]
    fn a_factory_makes_faces_from_files(at in any::<prop::sample::Index>(), asked in 0_u32..10, count in 0_u32..3, index in 0_u32..5, simulations in 0_u32..5) {
        let table = held(at.index(families()));
        let mut memory = memory();
        let files = Va::new(OUT + 8);
        givers(&table, &mut memory).guest.write(files, &5_u32.to_le_bytes()).unwrap();
        let args = (ComObject(7), EnumNumber(asked), DataLength(count), files, Index(index), EnumNumber(simulations), out());
        let row = table.look.row;
        let valid = simulations <= 3 && count == 1 && index < row.faces;
        match FaceOfFiles::choose(&mut givers(&table, &mut memory), args) {
            Ok(Choice::Give(Wanted::Made { factory: 7, file: 5, look, kind }, _)) => {
                prop_assert!(valid && (asked == row.kind || asked == 6 || (asked == 0 && row.kind == 1)));
                prop_assert_eq!((look.row.index, look.added, kind), (index, simulations, if asked == 6 { row.kind } else { asked }));
            }
            Ok(Choice::Refuse(result)) => {
                let format = valid && result == 0x8898_5000;
                prop_assert!(format || result == 0x8007_0057);
            }
            Ok(Choice::Give(..)) => prop_assert!(false),
            Err(_) => prop_assert!(valid),
        }
        let other = (ComObject(3), EnumNumber(asked), DataLength(count), files, Index(index), EnumNumber(simulations), out());
        prop_assert!(FaceOfFiles::choose(&mut givers(&table, &mut memory), other).is_err());
    }

    #[test]
    fn a_family_gives_its_names_and_matches(at in any::<prop::sample::Index>(), weight in 0_u32..1000, stretch in 0_u32..10, style in 0_u32..3) {
        let table = held(at.index(families()));
        let asked = (ComObject(2), EnumNumber(weight), EnumNumber(stretch), EnumNumber(style), out());
        let (names, _) = chosen::<NamesOfFamily>(&table, (ComObject(2), out())).unwrap();
        prop_assert_eq!(names, Some(Wanted::Strings(texts(table.row.names))));
        let (first, _) = chosen::<FirstMatch>(&table, asked).unwrap();
        let first_in_family = matches!(&first, Some(Wanted::Font { home: HOME, look }) if table.row.fonts.iter().any(|row| core::ptr::eq(*row, look.row)));
        prop_assert!(first_in_family);
        let (all, _) = chosen::<AllMatches>(&table, asked).unwrap();
        let all_real = matches!(&all, Some(Wanted::List { home: HOME, fonts }) if fonts.len() == table.row.real.len());
        prop_assert!(all_real);
    }

    #[test]
    fn a_font_gives_its_family_and_names(at in any::<prop::sample::Index>()) {
        let table = held(at.index(families()));
        let (family, _) = chosen::<FamilyOfFont>(&table, (ComObject(3), out())).unwrap();
        prop_assert_eq!(family, Some(Wanted::Held(2)));
        let (names, _) = chosen::<NamesOfFont>(&table, (ComObject(3), out())).unwrap();
        prop_assert_eq!(names, Some(Wanted::Strings(table.look.names())));
        prop_assert!(chosen::<NamesOfFont>(&table, (ComObject(2), out())).is_err());
    }
}
