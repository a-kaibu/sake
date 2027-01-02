use proptest::prelude::*;

use super::*;

const SIZES: Sizes = Sizes { size: 0x5000, largest: 0x9000, own: 0x2000, shared: 0x1000, most: 0x1000, data: 0x2000, stack: 0x1000, executable: 0x2000, tables: 3, locked: 0 };

fn report(life: Life) -> Report<'static> {
    Report { name: b"a\nb\\", life, process: 5, thread: 5, parent: 1, tracer: 0, group: 4, session: 3, user: 1000, user_group: 1001, no_new_privileges: false, huge_pages: HugePages::Allowed, seccomp: (0, 0), capable: false, named: false, queued: 2, queue_limit: 16_384, signals: [1, 2, 3, 4, 5], switches: [6, 7], threads: 8 }
}

fn text(out: Vec<u8>) -> String {
    String::from_utf8(out).unwrap()
}

#[test]
fn every_field_is_in_the_order_linux_writes() {
    let alive = Life::Alive { activity: Activity::Sleeping, umask: 0o22, descriptors: 64, sizes: SIZES, text: 0x1000 };
    let out = text(status(&report(alive)));
    let labels: Vec<&str> = out.lines().map(|line| line.split(':').next().unwrap()).collect();
    assert_eq!(labels.len(), 59);
    assert!(out.starts_with("Name:\ta\\nb\\\\\nUmask:\t0022\nState:\tS (sleeping)\n"));
    assert!(out.contains("\nVmPeak:\t      36 kB\nVmSize:\t      20 kB\n"));
    assert!(out.contains("\nVmHWM:\t      12 kB\nVmRSS:\t      12 kB\n"));
    assert!(out.contains("\nVmExe:\t       4 kB\nVmLib:\t       4 kB\nVmPTE:\t      12 kB\n"));
    assert!(out.contains("\nSigQ:\t2/16384\nSigPnd:\t0000000000000001\nShdPnd:\t0000000000000002\n"));
    assert!(out.contains("\nCapEff:\t0000000000000000\nCapBnd:\t000001ffffffffff\n"));
    assert!(out.ends_with("voluntary_ctxt_switches:\t6\nnonvoluntary_ctxt_switches:\t7\n"));
}

#[test]
fn the_ended_have_no_memory() {
    let out = text(status(&report(Life::Ended)));
    assert!(out.contains("State:\tZ (zombie)\n"));
    assert!(out.contains("FDSize:\t0\n"));
    assert!(!out.contains("Umask") && !out.contains("Vm"));
}

#[test]
fn the_superuser_holds_every_capability() {
    let out = text(status(&Report { user: 0, ..report(Life::Ended) }));
    assert!(out.contains("CapPrm:\t000001ffffffffff\nCapEff:\t000001ffffffffff\n"));
}

#[test]
fn areas_are_counted_by_what_they_allow() {
    let area = |writable, executable, stack, shared| Mapped { length: 1, writable, executable, stack, shared };
    let counted = |area| {
        let mut sizes = Sizes::default();
        sizes.add(area);
        [sizes.size, sizes.data, sizes.stack, sizes.executable]
    };
    assert_eq!(counted(area(true, true, true, false)), [1, 0, 1, 0]);
    assert_eq!(counted(area(false, true, false, false)), [1, 0, 0, 1]);
    assert_eq!(counted(area(true, true, false, false)), [1, 1, 0, 0]);
    assert_eq!(counted(area(true, false, false, true)), [1, 0, 0, 0]);
    assert_eq!(counted(area(false, false, false, false)), [1, 0, 0, 0]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn tables_cover_what_is_placed(pieces in prop::collection::vec((1_u64..2000, 1_u64..2000), 0..20)) {
        let (mut ranges, mut at) = (Vec::new(), 0_u64);
        for (gap, length) in pieces {
            let start = at.saturating_add(gap.saturating_mul(0x10_0000));
            at = start.saturating_add(length.saturating_mul(0x10_0000));
            ranges.push(start..at);
        }
        let model: usize = [21, 30, 39]
            .into_iter()
            .map(|shift| ranges.iter().flat_map(|std::ops::Range { start, end }| (start >> shift)..=(end.saturating_sub(1) >> shift)).collect::<std::collections::BTreeSet<u64>>().len())
            .sum();
        prop_assert_eq!(tables(&ranges), u64::try_from(model).unwrap());
    }

    #[test]
    fn the_peaks_are_never_below_the_present(size: u32, largest: u32, own: u32, most: u32) {
        let sizes = Sizes { size: size.into(), largest: largest.into(), own: own.into(), most: most.into(), shared: 0, ..SIZES };
        let alive = Life::Alive { activity: Activity::Running, umask: 0, descriptors: 64, sizes, text: 0 };
        let out = text(status(&report(alive)));
        let field = |label: &str| out.lines().find_map(|line| line.strip_prefix(label)).unwrap().trim().trim_end_matches(" kB").parse::<u64>().unwrap();
        prop_assert!(field("VmPeak:\t") >= field("VmSize:\t"));
        prop_assert!(field("VmHWM:\t") >= field("VmRSS:\t"));
    }
}

proptest! {
    #[test]
    fn counted_areas_do_not_depend_on_their_order(areas in prop::collection::vec((0_u64..0x1_0000, any::<[bool; 4]>()), 0..12)) {
        let areas: Vec<Mapped> = areas.into_iter().map(|(length, [writable, executable, stack, shared])| Mapped { length, writable, executable, stack, shared }).collect();
        let counted = |areas: &mut dyn Iterator<Item = &Mapped>| {
            let mut sizes = Sizes::default();
            for area in areas {
                sizes.add(*area);
            }
            sizes
        };
        let sizes = counted(&mut areas.iter());
        prop_assert_eq!(sizes, counted(&mut areas.iter().rev()));
        prop_assert_eq!(sizes.size, areas.iter().map(|area| area.length).sum::<u64>());
        prop_assert!(sizes.stack.saturating_add(sizes.executable).saturating_add(sizes.data) <= sizes.size);
        prop_assert_eq!(sizes.stack, areas.iter().filter(|area| area.stack).map(|area| area.length).sum::<u64>());
    }
}

proptest! {
    /// `statm` の欄は、`status` の作るのと同じ量をページで数える。
    #[test]
    fn the_pages_are_counted(size in 0_u64..0x1_0000, own in 0_u64..0x1_0000, shared in 0_u64..0x1_0000, data in 0_u64..0x1_0000, stack in 0_u64..0x1_0000) {
        let page = |pages: u64| pages.saturating_mul(4096);
        let sizes = Sizes { size: page(size), own: page(own), shared: page(shared), data: page(data), stack: page(stack), ..Sizes::default() };
        let words: Vec<u64> = String::from_utf8(statm(&sizes)).unwrap().split_whitespace().map(|word| word.parse().unwrap()).collect();
        prop_assert_eq!(words, vec![size, own.saturating_add(shared), shared, 0, 0, data.saturating_add(stack), 0]);
    }
}

proptest! {
    /// `fdinfo` の四行から、位置と旗と番号が読み戻せる。
    #[test]
    fn the_descriptor_fields_read_back(position in 0_i64..i64::MAX, flags: u32, mount in 0_usize..64, inode: u64) {
        let text = String::from_utf8(fdinfo(Opening { position, flags, mount, inode })).unwrap();
        let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(":\t")).unwrap();
        prop_assert_eq!(field("pos").parse::<i64>().unwrap(), position);
        prop_assert_eq!(u32::from_str_radix(field("flags"), 8).unwrap(), flags);
        prop_assert_eq!(field("mnt_id").parse::<usize>().unwrap(), mount);
        prop_assert_eq!(field("ino").parse::<u64>().unwrap(), inode);
    }
}

#[test]
fn disabled_huge_pages_are_shown() {
    let sizes = Sizes { size: 4096, largest: 4096, locked: 0, own: 4096, shared: 0, most: 4096, data: 0, stack: 0, executable: 0, tables: 1 };
    for (huge_pages, line) in [(HugePages::Allowed, "THP_enabled:\t1\n"), (HugePages::Disabled, "THP_enabled:\t0\n")] {
        let life = Life::Alive { activity: Activity::Running, umask: 0o22, descriptors: 64, sizes, text: 0 };
        assert!(text(status(&Report { huge_pages, ..report(life) })).contains(line));
    }
}
