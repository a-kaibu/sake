//! 面の問い合わせの性質。比べる相手は、面に入れた値と、ゲストに書かれたバイト。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_raster::surface::plane::{Format, Plane};
use sake_winapi::guest::Guest;

use super::*;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object, Table};
use crate::planes::Owner;
use crate::surface::{Surface, Traits};
use crate::wire::PixelFormat;

/// 面の番地。
const THIS: ComObject = ComObject(0x40);
/// 鍵・データ・大きさ・出力先の番地。
const KEY: Va = Va::new(0x100);
const DATA: Va = Va::new(0x200);
const SIZE: Va = Va::new(0x300);
const OUT: Va = Va::new(0x400);

/// 性質 `caps` の面を一つだけ持つ表。
fn table(caps: u32, version: SurfaceVersion) -> Table {
    let traits = Traits { caps: Caps2 { caps, ..Caps2::default() }, described: PixelFormat { bits: 32, ..PixelFormat::default() }, mipmaps: None, key: None, stage: None, kept: 0 };
    let plane = Plane::surface(Size { width: 4, height: 2 }, Format::Rgb32).unwrap();
    let surface = Surface::new(Owner::borrowed(0), traits, plane, None, version);
    let mut table = Table::default();
    table.objects.insert(THIS.0, Object { refs: 1, kind: Kind::Surface(Box::new(surface)), serial: 0 });
    table
}

/// 番地 0x100 から 0x500 を持つ、0 で埋めたメモリ。
fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x500).map(|at| (at, 0)).collect()
}

/// 表とメモリを借りて `call` を呼ぶ。
fn run<T>(table: &mut Table, memory: &mut BTreeMap<u32, u8>, call: impl FnOnce(Surfaces<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
    call(Surfaces { table, guest: Guest::sole(memory) })
}

/// 番地 `at` の語。
fn word(memory: &mut BTreeMap<u32, u8>, at: Va) -> u32 {
    u32::from_le_bytes(Guest::sole(memory).read(at).unwrap())
}

fn version() -> impl Strategy<Value = SurfaceVersion> {
    prop_oneof![Just(SurfaceVersion::First), Just(SurfaceVersion::Second), Just(SurfaceVersion::Third), Just(SurfaceVersion::Fourth), Just(SurfaceVersion::Seventh)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ddraw_private_data_comes_back(data in proptest::collection::vec(any::<u8>(), 1..64), room in 0..96_u32) {
        let (mut table, mut memory) = (table(0, SurfaceVersion::Seventh), memory());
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
        let (mut table, mut memory) = (table(0, SurfaceVersion::Seventh), memory());
        for _ in 0..changes {
            run(&mut table, &mut memory, |s| change_uniqueness_value(s, (THIS,))).unwrap();
        }
        run(&mut table, &mut memory, |s| get_uniqueness_value(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), changes.saturating_add(1));
    }

    #[test]
    fn ddraw_lod_and_priority_depend_on_textures(caps in any::<u32>(), value in any::<u32>()) {
        let (mut table, mut memory) = (table(caps, SurfaceVersion::Seventh), memory());
        let expected = if caps & DDSCAPS_TEXTURE != 0 { E_INVALIDARG } else { DDERR_INVALIDOBJECT };
        let answers = [
            run(&mut table, &mut memory, |s| get_lod(s, (THIS, OUT))).unwrap().value,
            run(&mut table, &mut memory, |s| set_lod(s, (THIS, Number(value)))).unwrap().value,
            run(&mut table, &mut memory, |s| get_priority(s, (THIS, OUT))).unwrap().value,
            run(&mut table, &mut memory, |s| set_priority(s, (THIS, Number(value)))).unwrap().value,
        ];
        prop_assert_eq!(answers, [expected; 4]);
    }

    #[test]
    fn ddraw_status_queries_read_their_flags(flags in prop_oneof![0..3_u32, any::<u32>()]) {
        let (mut table, mut memory) = (table(0, SurfaceVersion::Seventh), memory());
        let lock = run(&mut table, &mut memory, |s| page_lock(s, (THIS, Flags(flags)))).unwrap().value;
        let unlock = run(&mut table, &mut memory, |s| page_unlock(s, (THIS, Flags(flags)))).unwrap().value;
        let blt = run(&mut table, &mut memory, |s| get_blt_status(s, (THIS, Flags(flags)))).unwrap().value;
        prop_assert_eq!((lock, unlock), if flags == 0 { (DD_OK, DD_OK) } else { (E_INVALIDARG, E_INVALIDARG) });
        prop_assert_eq!(blt, if flags == 0 { E_INVALIDARG } else { DD_OK });
        prop_assert_eq!(run(&mut table, &mut memory, |s| is_lost(s, (THIS,))).unwrap().value, DD_OK);
        prop_assert_eq!(run(&mut table, &mut memory, |s| restore(s, (THIS,))).unwrap().value, DD_OK);
    }

    #[test]
    fn ddraw_lookups_lead_to_the_surface(other in any::<u32>()) {
        let (mut table, mut memory) = (table(0, SurfaceVersion::Seventh), memory());
        prop_assume!(other != THIS.0);
        prop_assert_eq!(table.core_of(other), other);
        let lost = run(&mut table, &mut memory, |s| is_lost(s, (ComObject(other),)));
        prop_assert!(matches!(lost, Err(Halt::Refused(_))));
        table.objects.insert(other, Object { refs: 1, kind: Kind::SurfaceFace { core: THIS.0, version: SurfaceVersion::First }, serial: 1 });
        prop_assert_eq!(table.core_of(other), THIS.0);
        prop_assert_eq!(table.surface_version(other).unwrap(), SurfaceVersion::First);
    }

    #[test]
    fn ddraw_descriptions_follow_the_version(version in version(), caps in any::<u32>(), size in prop_oneof![Just(0x6c_u32), Just(0x7c), any::<u32>()]) {
        let (mut table, mut memory) = (table(caps, version), memory());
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
        let (mut table, mut memory) = (table(0, SurfaceVersion::Seventh), memory());
        let written = run(&mut table, &mut memory, |s| get_uniqueness_value(s, (THIS, Va::new(at))));
        prop_assert!(matches!(written, Err(Halt::Refused(_))));
    }
}
