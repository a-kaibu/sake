//! クリッパの関数の性質。比べる相手は、渡したリストと、ゲストに書かれたバイト。

use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::*;
use crate::borrow::bench::{DATA, KEY, OUT, SIZE, THIS, memory, poke, run, surface, table, word};
use crate::faces::SurfaceVersion;
use crate::objects::Table;
use crate::planes::Clipper;

/// クリッパを一つだけ持つ表。
fn clippers(hwnd: u32, pending: bool) -> Table {
    table(Kind::Clipper(Clipper { hwnd: (hwnd != 0).then_some(Hwnd(hwnd)), owner: None, list: None, pending }))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ddraw_clip_lists_come_back(words in proptest::collection::vec(any::<i32>(), 4..24)) {
        let (mut table, mut memory) = (clippers(0, false), memory());
        let rects: Vec<&[i32; 4]> = words.as_chunks::<4>().0.iter().collect();
        let count = u32::try_from(rects.len()).unwrap().saturating_sub(1);
        let header = sizes::region_header(count).unwrap();
        let mut list: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
        list.extend(rects.iter().flat_map(|rect| rect.iter().flat_map(|word| word.to_le_bytes())));
        poke(&mut memory, DATA, &list);
        let set = run(&mut table, &mut memory, |s| set_clip_list(s, (THIS, DATA, Flags(0)))).unwrap();
        prop_assert_eq!(set.value, DD_OK);
        run(&mut table, &mut memory, |s| get_clip_list(s, (THIS, KEY, Va::new(0), SIZE))).unwrap();
        let needed = word(&mut memory, SIZE);
        prop_assert_eq!(usize::try_from(needed).unwrap(), list.len());
        run(&mut table, &mut memory, |s| get_clip_list(s, (THIS, KEY, OUT, SIZE))).unwrap();
        for at in (0..needed).step_by(4) {
            prop_assert_eq!(word(&mut memory, Va::new(OUT.get().saturating_add(at))), word(&mut memory, Va::new(DATA.get().saturating_add(at))));
        }
        run(&mut table, &mut memory, |s| set_clip_list(s, (THIS, Va::new(0), Flags(0)))).unwrap();
        let none = run(&mut table, &mut memory, |s| get_clip_list(s, (THIS, KEY, OUT, SIZE))).unwrap();
        prop_assert_eq!(none.value, DDERR_NOCLIPLIST);
    }

    #[test]
    fn ddraw_clippers_answer_queries(hwnd in any::<u32>(), pending in any::<bool>()) {
        let (mut table, mut memory) = (clippers(hwnd, pending), memory());
        let first = run(&mut table, &mut memory, |s| initialize_clipper(s, (THIS, THIS, Flags(0)))).unwrap();
        prop_assert_eq!(first.value, if pending { DD_OK } else { DDERR_ALREADYINITIALIZED });
        run(&mut table, &mut memory, |s| get_hwnd(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), hwnd);
        let changed = run(&mut table, &mut memory, |s| is_clip_list_changed(s, (THIS, DATA))).unwrap();
        prop_assert_eq!((changed.value, word(&mut memory, DATA)), (DD_OK, 1));
        poke(&mut memory, KEY, &IID_CLIPPER);
        let asked = run(&mut table, &mut memory, |s| query_interface_clipper(s, (THIS, KEY, SIZE))).unwrap();
        prop_assert_eq!((asked.value, word(&mut memory, SIZE)), (DD_OK, THIS.0));
        prop_assert_eq!(table.objects.get(&THIS.0).unwrap().refs, 2);
    }

    #[test]
    fn ddraw_surfaces_lend_their_clippers(clipper in 1..0x40_u32) {
        let mut held = surface(0, SurfaceVersion::Seventh);
        held.clipper = Some(clipper);
        let (mut table, mut memory) = (table(Kind::Surface(Box::new(held))), memory());
        let missing = run(&mut table, &mut memory, |s| get_clipper(s, (THIS, OUT)));
        prop_assert!(missing.is_err());
        table.objects.insert(clipper, crate::objects::Object { refs: 1, kind: Kind::Clipper(Clipper { hwnd: None, owner: None, list: None, pending: false }), serial: 1 });
        run(&mut table, &mut memory, |s| get_clipper(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), clipper);
        prop_assert_eq!(table.objects.get(&clipper).unwrap().refs, 2);
    }
}
