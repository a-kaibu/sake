use proptest::prelude::*;

use super::*;
use crate::testing::{Styled, thread_of, windows_styled};

struct Plain;

impl KeptDcs for Plain {
    fn keeps_dc(&self, _: Hwnd) -> bool {
        false
    }
}

const PARENT: Hwnd = Hwnd(0x10);

/// 親の下に、見えるか隠れた子が並ぶ表。どれも画面の左上の 1x1。
fn family(shown: &[bool]) -> Windows {
    let kids: Vec<Hwnd> = (0..).map(|index: u32| Hwnd(index.saturating_add(0x20))).take(shown.len()).collect();
    let parent = (PARENT, Styled { thread: 1, family: Family::Top, children: kids.clone(), style: 0, ex_style: 0, visible: true });
    let children = kids.into_iter().zip(shown).map(|(hwnd, &visible)| {
        (hwnd, Styled { thread: 1, family: Family::Child { parent: PARENT, id: 0 }, children: Vec::new(), style: 0, ex_style: 0, visible })
    });
    windows_styled(core::iter::once(parent).chain(children))
}

fn asked(windows: &Windows, flags: u32, given: Option<Region>) -> Result<Option<Region>, Halt> {
    let view = || Cutting { windows, kept: &Plain, thread: thread_of(1) };
    let mut step = GetDcEx::start(view(), (PARENT, Hrgn(7), Flags(flags)))?;
    loop {
        let Step::Ask(ask, next) = step else { return Err(refused()) };
        match ask {
            Cutter::Make { system, .. } => return Ok(system),
            Cutter::CutRegion { .. } => step = GetDcEx::resume(view(), next, Cutted::Region(given.clone()))?,
            Cutter::Screen | Cutter::SameProcess { .. } | Cutter::Frame { .. } => return Err(refused()),
        }
    }
}

const CACHE: u32 = 0x2;
const CHILDREN: u32 = 0x8;
const EXCLUDE: u32 = 0x40;
const INTERSECT: u32 = 0x80;

fn inside(region: &Region, x: i64, y: i64) -> bool {
    region.areas().iter().any(|area| {
        let one = Area::at(Point { x, y }, sake_geom::Size { width: 1, height: 1 });
        !area.intersect(one).is_empty()
    })
}

proptest! {
    #[test]
    fn the_limit_is_the_client_without_the_children_and_the_cut(
        shown in proptest::collection::vec(any::<bool>(), 0..4),
        flags in prop::sample::select(vec![0, CHILDREN]),
        cut in prop::sample::select(vec![0, INTERSECT, EXCLUDE]),
        left in -2i64..2, top in -2i64..2, width in 0i64..3, height in 0i64..3,
    ) {
        let windows = family(&shown);
        let given = Region::rect(Area::at(Point { x: left, y: top }, sake_geom::Size { width, height }));
        let system = asked(&windows, CACHE | flags | cut, Some(given.clone())).unwrap();
        let trimmed = flags == CHILDREN && shown.contains(&true);
        prop_assert_eq!(system.is_some(), trimmed || cut != 0);
        if let Some(system) = system {
            for x in -3i64..3 {
                for y in -3i64..3 {
                    let client = x == 0 && y == 0;
                    let child = trimmed && client;
                    let kept = match cut {
                        INTERSECT => inside(&given, x, y),
                        EXCLUDE => !inside(&given, x, y),
                        _ => true,
                    };
                    prop_assert_eq!(inside(&system, x, y), client && !child && kept);
                }
            }
        }
    }

    #[test]
    fn a_handle_that_is_not_a_region_is_refused(cut in prop::sample::select(vec![INTERSECT, EXCLUDE])) {
        prop_assert!(asked(&family(&[]), CACHE | cut, None).is_err());
    }
}
