//! CI の Windows の記録の違い (guest/windows-2025) の全てが、その記録に当たる。

use std::path::{Path, PathBuf};

use sake_guestbuild::guests;
use sake_guestbuild::record::{Measured, matches, measured_there};

fn guest(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest").join(name)
}

#[test]
fn every_recorded_difference_applies_to_its_golden() {
    let list = guests::read(&guest("")).unwrap();
    let mut seen = 0_usize;
    for entry in std::fs::read_dir(guest("windows-2025")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let entry = list.iter().find(|entry| entry.name == name).unwrap();
        let golden = std::fs::read(guest(&format!("{name}.golden"))).unwrap();
        let changes = std::fs::read_to_string(&path).unwrap();
        let native = measured_there(&golden, &changes).unwrap();
        let measured = Measured { changes: &changes, two_ways: entry.two_ways, same: &entry.same };
        assert_eq!(matches(&golden, Some(measured), &native), Ok(true), "{name}");
        assert_eq!(matches(&golden, Some(measured), &golden), Ok(entry.two_ways), "{name}");
        seen += 1;
    }
    assert!(seen > 80);
}
