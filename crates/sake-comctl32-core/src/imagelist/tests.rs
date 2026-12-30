//! 覚えた並びを尋ねて壊す。

use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::Grain;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{ImageList, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{Destroy, List, Lists, get_bk_color, get_icon_size, get_image_count, get_image_info};

const HANDLE: u32 = 0x10;
const OUT: u32 = 0x1000;

#[derive(Default)]
struct World {
    memory: BTreeMap<u32, u8>,
    lists: BTreeMap<u32, List>,
    destroyed: BTreeSet<u32>,
    bench: (i32, i32),
}

impl World {
    fn view(&mut self) -> Lists<'_> {
        Lists { guest: Guest::sole(&mut self.memory), lists: &mut self.lists, destroyed: &mut self.destroyed, bench: &mut self.bench }
    }
}

fn list() -> impl Strategy<Value = List> {
    ((1..64_u32, 1..64_u32), 0..40_u32, any::<u32>(), proptest::option::of(1..100_u32)).prop_map(|((width, height), count, background, mask)| List {
        size: [width, height],
        count,
        capacity: count,
        grow: None,
        grain: Grain::Screen,
        background,
        image: Hgdi(200),
        mask: mask.map(Hgdi),
        untouched: false,
        blend: None,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 覚えた並びの色・数・大きさ・枠を答え、壊すと帯を全て消して数は 0 になる。
    #[test]
    fn answers_and_destroys(list in list(), index in any::<u32>()) {
        let mut world = World { bench: (3, 4), ..World::default() };
        world.lists.insert(HANDLE, list.clone());
        for at in 0..64_u32 {
            world.memory.insert(OUT.saturating_add(at), 0);
        }
        let handle = ImageList(HANDLE);
        prop_assert_eq!(get_bk_color(world.view(), (handle,)).map(|answer| answer.value), Ok(list.background));
        prop_assert_eq!(get_image_count(world.view(), (handle,)).map(|answer| answer.value), Ok(list.count));
        prop_assert_eq!(get_icon_size(world.view(), (handle, Va::new(OUT), Va::new(OUT.saturating_add(4)))).map(|answer| answer.value), Ok(1));
        prop_assert_eq!(world.view().guest.words::<2>(Va::new(OUT)), Ok(list.size));
        let inside = get_image_info(world.view(), (handle, Index(index), Va::new(OUT)));
        prop_assert_eq!(inside.map(|answer| answer.value), Ok(u32::from(index < list.count)));

        let mut deleted = Vec::new();
        let mut step = Destroy::start(world.view(), (handle,));
        while let Ok(Step::Ask(ask, next)) = step {
            deleted.push(ask.0);
            step = Destroy::resume(world.view(), next, ());
        }
        let expected: Vec<Hgdi> = [Some(list.image), list.mask].into_iter().flatten().collect();
        prop_assert_eq!(deleted, expected);
        prop_assert_eq!(world.bench, (0, 0));
        prop_assert_eq!(get_image_count(world.view(), (handle,)).map(|answer| answer.value), Ok(0));
        prop_assert!(matches!(get_bk_color(world.view(), (handle,)), Err(Halt::Refused(_))));
    }
}
