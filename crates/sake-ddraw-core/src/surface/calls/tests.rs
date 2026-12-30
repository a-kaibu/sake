//! 面の問い合わせの性質。比べる相手は、面に入れた値と、ゲストに書かれたバイト。

use proptest::prelude::*;
use sake_winapi::guest::Guest;

use super::*;
use crate::borrow::bench::{DATA, KEY, OUT, SIZE, THIS, memory, run, surface, table, word};
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object, Table};

/// 性質 `caps` の面を一つだけ持つ表。
fn surfaces(caps: u32, version: SurfaceVersion) -> Table {
    table(Kind::Surface(Box::new(surface(caps, version))))
}

fn version() -> impl Strategy<Value = SurfaceVersion> {
    prop_oneof![Just(SurfaceVersion::First), Just(SurfaceVersion::Second), Just(SurfaceVersion::Third), Just(SurfaceVersion::Fourth), Just(SurfaceVersion::Seventh)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ddraw_private_data_comes_back(data in proptest::collection::vec(any::<u8>(), 1..64), room in 0..96_u32) {
        let (mut table, mut memory) = (surfaces(0, SurfaceVersion::Seventh), memory());
        let length = u32::try_from(data.len()).unwrap();
        Guest::sole(&mut memory).write(DATA, &data).unwrap();
        run(&mut table, &mut memory, |s| set_private_data(s, (THIS, KEY, DATA, DataLength(length), Flags(0)))).unwrap();
        Guest::sole(&mut memory).write(SIZE, &room.to_le_bytes()).unwrap();
        let got = run(&mut table, &mut memory, |s| get_private_data(s, (THIS, KEY, OUT, SIZE))).unwrap();
        prop_assert_eq!(got.value, if room < length { DDERR_MOREDATA } else { DD_OK });
        prop_assert_eq!(word(&mut memory, SIZE), length);
        let copied = Guest::sole(&mut memory).read_vec(OUT, data.len()).unwrap();
        prop_assert_eq!(copied, if room < length { vec![0; data.len()] } else { data });
        let freed = run(&mut table, &mut memory, |s| free_private_data(s, (THIS, KEY))).unwrap();
        let again = run(&mut table, &mut memory, |s| free_private_data(s, (THIS, KEY))).unwrap();
        prop_assert_eq!((freed.value, again.value), (DD_OK, DDERR_NOTFOUND));
    }

    #[test]
    fn ddraw_uniqueness_counts_changes(changes in 0..5_u32) {
        let (mut table, mut memory) = (surfaces(0, SurfaceVersion::Seventh), memory());
        for _ in 0..changes {
            run(&mut table, &mut memory, |s| change_uniqueness_value(s, (THIS,))).unwrap();
        }
        run(&mut table, &mut memory, |s| get_uniqueness_value(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), changes.saturating_add(1));
    }

    #[test]
    fn ddraw_lod_and_priority_depend_on_textures(caps in any::<u32>(), value in any::<u32>()) {
        let (mut table, mut memory) = (surfaces(caps, SurfaceVersion::Seventh), memory());
        let expected = if caps & DDSCAPS_TEXTURE != 0 { E_INVALIDARG } else { DDERR_INVALIDOBJECT };
        let answers = [
            run(&mut table, &mut memory, |s| get_lod_or_priority(s, (THIS, OUT))).unwrap().value,
            run(&mut table, &mut memory, |s| set_lod_or_priority(s, (THIS, Number(value)))).unwrap().value,
        ];
        prop_assert_eq!(answers, [expected; 2]);
    }

    #[test]
    fn ddraw_status_queries_read_their_flags(flags in prop_oneof![0..3_u32, any::<u32>()]) {
        let (mut table, mut memory) = (surfaces(0, SurfaceVersion::Seventh), memory());
        let lock = run(&mut table, &mut memory, |s| page_lock(s, (THIS, Flags(flags)))).unwrap().value;
        let unlock = run(&mut table, &mut memory, |s| page_unlock(s, (THIS, Flags(flags)))).unwrap().value;
        let blt = run(&mut table, &mut memory, |s| get_blt_status(s, (THIS, Flags(flags)))).unwrap().value;
        prop_assert_eq!((lock, unlock), if flags == 0 { (DD_OK, DD_OK) } else { (E_INVALIDARG, E_INVALIDARG) });
        prop_assert_eq!(blt, if flags == 0 { E_INVALIDARG } else { DD_OK });
        prop_assert_eq!(run(&mut table, &mut memory, |s| keep(s, (THIS,))).unwrap().value, DD_OK);
    }

    #[test]
    fn ddraw_lookups_lead_to_the_surface(other in any::<u32>()) {
        let (mut table, mut memory) = (surfaces(0, SurfaceVersion::Seventh), memory());
        prop_assume!(other != THIS.0);
        prop_assert_eq!(table.core_of(other), other);
        let lost = run(&mut table, &mut memory, |s| keep(s, (ComObject(other),)));
        prop_assert!(matches!(lost, Err(Halt::Refused(_))));
        table.objects.insert(other, Object { refs: 1, kind: Kind::SurfaceFace { core: THIS.0, version: SurfaceVersion::First }, serial: 1 });
        prop_assert_eq!(table.core_of(other), THIS.0);
        prop_assert_eq!(table.surface_version(other).unwrap(), SurfaceVersion::First);
        table.surface_mut(other).unwrap().rewritten();
        prop_assert_eq!(table.surface(THIS.0).unwrap().uniqueness, 2);
    }

    #[test]
    fn ddraw_descriptions_follow_the_version(version in version(), caps in any::<u32>(), size in prop_oneof![Just(0x6c_u32), Just(0x7c), any::<u32>()]) {
        let (mut table, mut memory) = (surfaces(caps, version), memory());
        Guest::sole(&mut memory).write(OUT, &size.to_le_bytes()).unwrap();
        let answer = run(&mut table, &mut memory, |s| get_surface_desc(s, (THIS, OUT))).unwrap().value;
        prop_assert_eq!(answer, if size == version.form().size() { DD_OK } else { E_INVALIDARG });
        run(&mut table, &mut memory, |s| surface_get_caps(s, (THIS, DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), caps);
        run(&mut table, &mut memory, |s| get_pixel_format(s, (THIS, KEY))).unwrap();
        prop_assert_eq!(word(&mut memory, Va::new(0x10c)), 32);
    }

    #[test]
    fn ddraw_unmapped_outputs_are_refused(at in 0x1000..u32::MAX) {
        let (mut table, mut memory) = (surfaces(0, SurfaceVersion::Seventh), memory());
        let written = run(&mut table, &mut memory, |s| get_uniqueness_value(s, (THIS, Va::new(at))));
        prop_assert!(matches!(written, Err(Halt::Refused(_))));
    }
}
