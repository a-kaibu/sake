use sake_geom::FillRule;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::figure::Kind;

use super::*;
use crate::tests::{put, words};

/// 番地 1 は道、2 はその口。
pub(crate) struct One {
    pub(crate) path: Path,
    pub(crate) outline: Outline,
}

impl Paths for One {
    fn opening(&mut self, at: u32) -> Option<&mut Path> {
        (at == 1).then_some(&mut self.path)
    }

    fn path(&self, at: u32) -> Option<&Path> {
        (at == 1).then_some(&self.path)
    }

    fn sink(&mut self, at: u32) -> Option<(&mut Path, &mut Outline)> {
        (at == 2).then_some((&mut self.path, &mut self.outline))
    }
}

struct World {
    one: One,
    memory: BTreeMap<u32, u8>,
}

fn world() -> World {
    let mut path = Path::default();
    path.open().unwrap();
    let outline = Outline { rule: FillRule::Alternate, kind: Kind::Path, mark: Flags::of(0), contours: Vec::new() };
    World { one: One { path, outline }, memory: (0x100..0x200).map(|at| (at, 0)).collect() }
}

impl World {
    fn sinks(&mut self) -> Sinks<'_> {
        Sinks { paths: &mut self.one, guest: Guest::sole(&mut self.memory) }
    }

    fn begin(&mut self) {
        assert_eq!(begin_figure(self.sinks(), (ComObject(2), Real::ZERO, Real::ZERO, EnumNumber(0))), Ok(Answer::new(0)));
    }
}

const DONE: Result<Answer, Halt> = Ok(Answer::new(0));

proptest! {
    #[test]
    fn counts_follow_the_figures(lines in 0u32..5, closed in 0u32..2) {
        let mut world = world();
        let sink = ComObject(2);
        world.begin();
        for _ in 0..lines {
            prop_assert_eq!(add_line(world.sinks(), (sink, Real::ONE, Real::ONE)), DONE);
        }
        prop_assert_eq!(end_figure(world.sinks(), (sink, EnumNumber(closed))), DONE);
        prop_assert_eq!(get_segment_count(world.sinks(), (ComObject(1), Va::new(0x100))), Ok(Answer::new(WRONG_STATE)));
        prop_assert_eq!(close(world.sinks(), (sink,)), DONE);
        prop_assert_eq!(get_segment_count(world.sinks(), (ComObject(1), Va::new(0x100))), DONE);
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![lines.wrapping_add(closed)]);
        prop_assert_eq!(get_figure_count(world.sinks(), (ComObject(1), Va::new(0x100))), DONE);
        prop_assert_eq!(words(&mut world.memory, 0x100, 1), vec![1]);
        prop_assert!(get_figure_count(world.sinks(), (sink, Va::new(0x100))).is_err());
    }

    #[test]
    fn faults_are_remembered(mode in 0u32..4, flags in 0u32..8) {
        let mut world = world();
        let sink = ComObject(2);
        prop_assert_eq!(set_fill_mode(world.sinks(), (sink, EnumNumber(mode))), DONE);
        prop_assert_eq!(set_segment_flags(world.sinks(), (sink, args::Flags(flags))), DONE);
        let expected = if mode < 2 && flags < 4 { 0 } else { E_INVALIDARG };
        prop_assert_eq!(close(world.sinks(), (sink,)), Ok(Answer::new(expected)));
        prop_assert_eq!(close(world.sinks(), (sink,)), Ok(Answer::new(WRONG_STATE)));
        prop_assert!(close(world.sinks(), (ComObject(1),)).is_err());
    }

    #[test]
    fn records_are_read(count in 0u32..3, records in any::<[u32; 14]>()) {
        let mut world = world();
        let sink = ComObject(2);
        put(&mut world.memory, 0x100, &records);
        let at = Va::new(0x100);
        world.begin();
        prop_assert_eq!(add_lines(world.sinks(), (sink, Va::new(0), DataLength(0))), DONE);
        prop_assert_eq!(add_lines(world.sinks(), (sink, at, DataLength(count))), DONE);
        prop_assert_eq!(add_beziers(world.sinks(), (sink, at, DataLength(count))), DONE);
        prop_assert_eq!(add_bezier(world.sinks(), (sink, at)), DONE);
        prop_assert_eq!(add_quadratic_beziers(world.sinks(), (sink, at, DataLength(count))), DONE);
        prop_assert_eq!(add_quadratic_bezier(world.sinks(), (sink, at)), DONE);
        prop_assert!(add_line(world.sinks(), (sink, Real::ONE, Real::ONE)).is_ok());
        prop_assert!(add_lines(world.sinks(), (sink, Va::new(0x1000), DataLength(1))).is_err());
        prop_assert!(add_lines(world.sinks(), (sink, Va::new(0), DataLength(1))).is_err());
        prop_assert_eq!(add_arc(world.sinks(), (sink, Va::new(0x100))), DONE);
        prop_assert!(add_arc(world.sinks(), (sink, Va::new(0))).is_err());
    }
}
