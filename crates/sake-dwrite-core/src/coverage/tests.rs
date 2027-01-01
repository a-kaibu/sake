use super::*;
use crate::fonts::{JAPANESE, WESTERN};

/// 全ての集まりの、ファイルの名前が `file` の書体。
fn looks(file: &str) -> Vec<Look> {
    let lists = [WESTERN.shapes, WESTERN.shapes_renewed, JAPANESE.shapes, JAPANESE.shapes_renewed];
    let rows = lists.into_iter().flat_map(|families| families.iter()).flat_map(|family| family.fonts);
    rows.copied().filter(|row| row.path.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(file))).map(|row| Look { row, added: 0 }).collect()
}

#[test]
fn every_measured_face_is_a_font_of_the_collections_and_not_placed_on_the_machine() {
    for (file, _, _) in FACES {
        assert!(!looks(file).is_empty(), "{file}");
        assert!(sake_testkit::machine_font(&file.to_ascii_lowercase()).is_err(), "{file}");
    }
}

#[test]
fn every_font_of_a_partly_placed_family_is_placed_or_measured() {
    let families = WESTERN.shapes.iter().filter(|family| family.names.iter().any(|(_, name)| *name == "Segoe UI" || *name == "Verdana"));
    for font in families.flat_map(|family| family.real) {
        let file = font.path.rsplit('\\').next().unwrap().to_ascii_lowercase();
        assert!(sake_testkit::machine_font(&file).is_ok() || measured(Look { row: font, added: 0 }, 0x41) == Some(true), "{file}");
    }
}
