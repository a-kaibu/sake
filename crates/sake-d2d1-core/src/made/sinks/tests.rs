use sake_geom::FillRule;
use sake_ordered::BTreeMap;
use sake_vector::figure::{Kind, Outline};
use sake_vector::marks::Flags;
use sake_vector::path::Path;
use sake_winapi::guest::Guest;

use super::*;
use crate::sink::tests::One;
use crate::tests::{put, words};

#[test]
fn a_path_opens_once() {
    let mut memory: BTreeMap<u32, u8> = (0x100..0x104).map(|at| (at, 0)).collect();
    let outline = Outline { rule: FillRule::Alternate, kind: Kind::Path, mark: Flags::of(0), contours: Vec::new() };
    let mut paths = One { path: Path::New, outline };
    let out = Va::new(0x100);
    let first = OpenSink::start(Sinks { paths: &mut paths, guest: Guest::sole(&mut memory) }, (ComObject(1), out)).unwrap();
    let Step::Ask(keeping, next) = first else { panic!("口を頼む") };
    assert_eq!(keeping, Keeping { device: 0, kept: Kept::Sink(1) });
    let done = OpenSink::resume(Sinks { paths: &mut paths, guest: Guest::sole(&mut memory) }, next, 0x2000);
    assert_eq!(done, Ok(Step::Done(Answer::new(0))));
    assert_eq!(words(&mut memory, 0x100, 1), [0x2000]);
    put(&mut memory, 0x100, &[7]);
    let again = OpenSink::start(Sinks { paths: &mut paths, guest: Guest::sole(&mut memory) }, (ComObject(1), out));
    assert_eq!(again, Ok(Step::Done(Answer::new(WRONG_STATE))));
    assert_eq!(words(&mut memory, 0x100, 1), [0]);
    let elsewhere = OpenSink::start(Sinks { paths: &mut paths, guest: Guest::sole(&mut memory) }, (ComObject(2), out));
    assert!(elsewhere.is_err());
}
