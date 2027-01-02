use crate::analysis::numbers::rules::Digits;
use crate::unknown::ids::Class;
use crate::layout::grips::Grip;
use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject, DataLength, EnumNumber, Number, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::*;
use crate::collections::Model;
use crate::collections::tests::every_font;
use crate::fonts::FontRow;
use crate::rendering::{MACHINE, Params};

/// ファイルは 2、実体は 3、描画の設定は 4、書体は 5。
pub(crate) struct Held(pub(crate) Look);

impl collections::Table for Held {
    fn collection(&self, _: ComObject) -> Option<(Model, bool)> {
        None
    }

    fn font(&self, ComObject(this): ComObject) -> Option<Look> {
        (this == 5).then_some(self.0)
    }

    fn face(&self, ComObject(this): ComObject) -> Option<Look> {
        (this == 3).then_some(self.0)
    }

    fn face_type(&self, this: ComObject) -> Option<u32> {
        self.face(this).map(|look| look.row.kind)
    }
}

impl rendering::Table for Held {
    fn params(&self, ComObject(this): ComObject) -> Option<Params> {
        (this == 4).then_some(MACHINE)
    }
}

impl file::Table for Held {
    fn file(&self, ComObject(this): ComObject) -> Option<(u32, &'static FontRow)> {
        (this == 2).then_some((0x1000, self.0.row))
    }

    fn loader(&self, _: ComObject) -> bool {
        false
    }
}

impl crate::unknown::Table for Held {
    fn class(&self, _: ComObject) -> Option<Class> {
        None
    }

    fn digits(&self, _: ComObject) -> Option<Digits> {
        None
    }

    fn grips(&self, _: ComObject) -> Vec<Grip> {
        Vec::new()
    }
}

impl Table for Held {}

pub(crate) const OUT: u32 = 0x2000;

pub(crate) fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 0x100).map(|at| (at, 0xAA)).collect()
}

pub(crate) fn glyphs<'a>(table: &'a Held, files: &'a [FontFile], memory: &'a mut BTreeMap<u32, u8>) -> Glyphs<'a> {
    Glyphs { table, files, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

pub(crate) fn read(memory: &BTreeMap<u32, u8>, from: u32, length: u32) -> Vec<u8> {
    (from..from.saturating_add(length)).map(|at| *memory.get(&at).unwrap()).collect()
}

pub(crate) fn held(at: prop::sample::Index) -> Held {
    Held(Look { row: at.get(&every_font()).to_owned(), added: 0 })
}

/// 道筋の最後の名前だけを持つ、面の無いファイル。
fn named(name: &str) -> FontFile {
    FontFile { machine: Some(name.to_owned()), faces: Vec::new(), strikes: Vec::new(), bytes: [].into() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_file_is_found_by_its_last_name(at in any::<prop::sample::Index>(), upper: bool, folder in "[A-Z]:(\\\\[a-z]{1,4}){0,2}") {
        let table = held(at);
        let name = table.0.row.path.rsplit('\\').next().unwrap();
        let name = if upper { name.to_ascii_uppercase() } else { name.to_ascii_lowercase() };
        let files = [named("other.ttf"), named(&name)];
        prop_assert_eq!(machine_file(&files, &format!("{folder}\\{name}")), Some(&files[1]));
        let found = machine_face(&files, table.0).map(|(file, index)| (file.clone(), u32::try_from(index).unwrap()));
        prop_assert_eq!(found, Some((files[1].clone(), table.0.row.index)));
        prop_assert_eq!(machine_face(&files[..1], table.0), None);
    }

    #[test]
    fn no_characters_give_no_glyphs(at in any::<prop::sample::Index>(), count in 0_u32..40) {
        let table = held(at);
        let mut memory = memory();
        let answer = get_glyph_indices(glyphs(&table, &[], &mut memory), (ComObject(3), Va::new(0), DataLength(count), Va::new(OUT)));
        prop_assert_eq!(answer, Ok(Answer::new(if count == 0 { S_OK } else { E_INVALIDARG })));
        prop_assert_eq!(read(&memory, OUT, count.saturating_mul(2)), vec![0; usize::try_from(count.saturating_mul(2)).unwrap()]);
        prop_assert_eq!(read(&memory, OUT.saturating_add(count.saturating_mul(2)), 1), vec![0xAA]);
        prop_assert!(get_glyph_indices(glyphs(&table, &[], &mut memory), (ComObject(2), Va::new(0), DataLength(count), Va::new(OUT))).is_err());
    }

    #[test]
    fn no_settings_recommend_nothing(at in any::<prop::sample::Index>(), em: u32, ratio: u32, measuring: u32) {
        let table = held(at);
        let mut memory = memory();
        let asked = |settings| (ComObject(3), SingleBits(em), SingleBits(ratio), EnumNumber(measuring), ComObject(settings), Va::new(OUT));
        prop_assert_eq!(get_recommended_rendering_mode(glyphs(&table, &[], &mut memory), asked(0)), Ok(Answer::new(E_INVALIDARG)));
        prop_assert_eq!(read(&memory, OUT, 4), vec![0; 4]);
        prop_assert!(get_recommended_rendering_mode(glyphs(&table, &[], &mut memory), asked(5)).is_err());
        prop_assert_eq!(get_recommended_rendering_mode(glyphs(&table, &[], &mut memory), asked(4)), Err(Halt::Refused(DwriteCase::AbsentFontFile.into())));
    }

    #[test]
    fn a_size_of_zero_gives_zero_metrics(at in any::<prop::sample::Index>(), ratio: u32) {
        let table = held(at);
        let mut memory = memory();
        let args = (ComObject(3), SingleBits(0), SingleBits(ratio), Va::new(0), Va::new(OUT));
        prop_assert_eq!(get_gdi_compatible_metrics(glyphs(&table, &[], &mut memory), args), Ok(Answer::new(E_INVALIDARG)));
        prop_assert_eq!(read(&memory, OUT, 20), vec![0; 20]);
    }

    #[test]
    fn no_glyph_numbers_zero_the_metrics(at in any::<prop::sample::Index>(), count in 0_u32..9) {
        let table = held(at);
        let mut memory = memory();
        let args = (ComObject(3), Va::new(0), DataLength(count), Va::new(OUT), Bool32(0));
        let step = GetDesignGlyphMetrics::start(glyphs(&table, &[], &mut memory), args);
        prop_assert!(matches!(step, Ok(Step::Done(answer)) if answer == Answer::new(E_INVALIDARG)));
        prop_assert_eq!(read(&memory, OUT, count.saturating_mul(28)), vec![0; usize::try_from(count.saturating_mul(28)).unwrap()]);
    }

    #[test]
    fn a_table_is_written_as_four_words(at in any::<prop::sample::Index>(), tag: u32, table_at in proptest::option::of(any::<(u32, u32)>())) {
        let table = held(at);
        let mut memory = memory();
        let places = [OUT, OUT + 4, OUT + 8, OUT + 12].map(Va::new);
        let [data, size, context, exists] = places;
        let step = TryGetFontTable::start(glyphs(&table, &[], &mut memory), (ComObject(3), Number(tag), data, size, context, exists));
        let Ok(Step::Ask(asked, next)) = step else { return Err(TestCaseError::fail("表を頼まない")) };
        prop_assert_eq!(asked, Needed::Table { face: 3, tag });
        let Ok(Step::Ask(asked, next)) = TryGetFontTable::resume(glyphs(&table, &[], &mut memory), next, table_at) else { return Err(TestCaseError::fail("準備を頼まない")) };
        prop_assert_eq!(asked, Needed::Works(Work::Table));
        let done = TryGetFontTable::resume(glyphs(&table, &[], &mut memory), next, None);
        prop_assert!(matches!(done, Ok(Step::Done(answer)) if answer == Answer::new(S_OK)));
        let expected = table_at.map_or([0; 4], |(base, length)| [base, length, 0, 1]);
        prop_assert_eq!(read(&memory, OUT, 16), expected.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>());
    }
}
