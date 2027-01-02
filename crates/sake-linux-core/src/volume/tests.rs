use proptest::prelude::*;

use super::*;

fn mount() -> impl Strategy<Value = Mount> {
    prop_oneof![Just(Mount::Root), Just(Mount::Processes), Just(Mount::Devices), Just(Mount::Shared), Just(Mount::Pipes), Just(Mount::Sockets), Just(Mount::Anonymous), Just(Mount::Namespaces)]
}

/// `bytes` の `at` からの `width` バイトの数。
fn read(bytes: &[u8], at: usize, width: usize) -> u64 {
    let mut word = [0; 8];
    word[..width].copy_from_slice(&bytes[at..at.checked_add(width).unwrap()]);
    u64::from_le_bytes(word)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn records_hold_the_numbers(
        mount in mount(),
        numbers in proptest::array::uniform4(prop_oneof![0..1000_u64, any::<u64>(), 0xffff_fffd..0x1_0000_0003_u64]),
    ) {
        let [blocks, free, files, free_files] = numbers;
        let volume = Volume { mount, blocks, free, files, free_files, settings: Settings::default() };
        // (欄の位置と幅: blocks bfree bavail files ffree)
        for (shape, size, start, width, tail) in [(Record::Narrow, 64_usize, 8_usize, 4_usize, 36_usize), (Record::Wide, 84, 8, 8, 56), (Record::Long, 120, 16, 8, 64)] {
            let fits = width == 8 || numbers.iter().all(|number| u32::try_from(*number).is_ok());
            let answer = record(volume, shape);
            if !fits {
                prop_assert_eq!(answer, Err(Errno::Overflow));
                continue;
            }
            let bytes = answer.unwrap();
            prop_assert_eq!(bytes.len(), size);
            for (index, value) in [blocks, free, free, files, free_files].into_iter().enumerate() {
                prop_assert_eq!(read(&bytes, start.saturating_add(index.saturating_mul(width)), width), value);
            }
            let step = if shape == Record::Long { 8 } else { 4 };
            prop_assert_eq!(read(&bytes, 0, step), mount.magic());
            prop_assert_eq!(read(&bytes, step, step), 4096);
            prop_assert_eq!(read(&bytes, tail.saturating_sub(8), 4), u64::from(mount.device()));
            prop_assert_eq!(read(&bytes, tail, step), 255);
            prop_assert_eq!(read(&bytes, tail.saturating_add(step), step), 4096);
            prop_assert_eq!(read(&bytes, tail.saturating_add(step.saturating_mul(2)), step), mount.flags());
        }
    }
}

/// 起動のときからある所を、ファイルの層が繋ぐ順に。番号と親は、繋ぎの番号。
fn started() -> [Added<'static>; 5] {
    let one = |id, under, built, point| Added { id, under, contents: Contents::Built(built), root: b"/", point, settings: Settings::default() };
    [one(0, None, Builtin::Root, b"/"), one(1, Some(0), Builtin::System, b"/sys"), one(2, Some(0), Builtin::Processes, b"/proc"), one(3, Some(0), Builtin::Devices, b"/dev"), one(4, Some(3), Builtin::Shared, b"/dev/shm")]
}

#[test]
fn the_mounts_are_listed() {
    let text = mounts(Room { blocks: 2, files: 3 }, &started());
    assert_eq!(text, b"tmpfs / tmpfs rw,relatime,size=8k,nr_inodes=3 0 0\nsysfs /sys sysfs rw,relatime 0 0\nproc /proc proc rw,relatime 0 0\ndevtmpfs /dev devtmpfs rw,relatime,size=8k,nr_inodes=3 0 0\ntmpfs /dev/shm tmpfs rw,relatime,size=8k,nr_inodes=3 0 0\n");
    let listed = b"nodev\tsysfs\nnodev\ttmpfs\nnodev\tproc\nnodev\tdevtmpfs\n";
    assert_eq!(filesystems(), listed);
    for line in text.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
        let kind = line.split(|byte| *byte == b' ').nth(2).unwrap();
        assert!(listed.split(|byte| *byte == b'\n').any(|known| known.ends_with(kind)));
    }
}

proptest! {
    #[test]
    fn a_mounted_size_reads_back(blocks in 0_u64..1 << 40, files: u64) {
        let text = String::from_utf8(mounts(Room { blocks, files }, &started())).unwrap();
        let read = |name: &str| -> Vec<u64> { text.split([',', ' ']).filter_map(|word| word.strip_prefix(name)?.trim_end_matches('k').parse().ok()).collect() };
        prop_assert_eq!(read("size="), vec![blocks.saturating_mul(4); 3]);
        prop_assert_eq!(read("nr_inodes="), vec![files; 3]);
    }
}

proptest! {
    #[test]
    fn the_mount_information_names_the_devices(blocks in 0_u64..1 << 40, files: u64) {
        let room = Room { blocks, files };
        let text = String::from_utf8(mount_info(room, &started())).unwrap();
        let fields: Vec<Vec<&str>> = text.lines().map(|line| line.split(' ').collect()).collect();
        let devices = [Mount::Root, Mount::System, Mount::Processes, Mount::Devices, Mount::Shared].map(|mount| format!("0:{}", mount.device()));
        prop_assert_eq!(fields.iter().map(|line| line[2]).collect::<Vec<_>>(), devices.iter().map(String::as_str).collect::<Vec<_>>());
        // (根の親は番号 1、`/proc` と `/dev` は根の下、`/dev/shm` は `/dev` の下)
        prop_assert_eq!(fields[0][1], "1");
        prop_assert_eq!(fields.iter().skip(1).map(|line| line[1]).collect::<Vec<_>>(), vec![fields[0][0], fields[0][0], fields[0][0], fields[3][0]]);
        // (同じ所と種類が `mounts` にも並ぶ)
        let short = String::from_utf8(mounts(room, &started())).unwrap();
        for (line, listed) in fields.iter().zip(short.lines()) {
            let listed: Vec<&str> = listed.split(' ').collect();
            prop_assert_eq!([line[4], line[7], line[8]], [listed[1], listed[2], listed[0]]);
        }
    }
}

proptest! {
    /// 出ない所の番号は、`mountinfo` に出るどの番号とも違う。
    #[test]
    fn unlisted_numbers_are_apart_from_listed_ones(id: u32) {
        let unlisted = [Unlisted::Pipes, Unlisted::Sockets, Unlisted::Anonymous, Unlisted::Namespaces].map(Unlisted::number);
        prop_assert!(!unlisted.contains(&listed_number(id)));
        for (one, number) in unlisted.iter().enumerate() {
            prop_assert_eq!(unlisted.iter().position(|other| other == number), Some(one));
        }
    }
}

proptest! {
    /// 後から繋いだ所の行は、名前の空白を 8 進にし、始めからある所の番号を親に持つ。
    #[test]
    fn an_added_mount_is_listed(number in 1_u32..1000, id in 1_u32..1000, user in 0_u32..3, nosuid: bool) {
        let contents = Contents::Temporary { instance: number, source: b"demo", mode: 0o700, user, group: 0 };
        let added = Added { id, under: Some(0), contents, root: b"/", point: b"/tmp/a b", settings: Settings { nosuid, ..Settings::default() } };
        let options = if nosuid { "rw,nosuid,relatime" } else { "rw,relatime" };
        let owner = if user == 0 { String::new() } else { format!(",uid={user}") };
        let info = String::from_utf8(mount_info(Room { blocks: 1, files: 1 }, &[added])).unwrap();
        let expected = format!("{} {} 0:{} / /tmp/a\\040b {options} - tmpfs demo rw,mode=700{owner},inode64", listed_number(id), listed_number(0), Mount::Temporary(number).device());
        prop_assert_eq!(info.lines().last(), Some(expected.as_str()));
        let table = String::from_utf8(mounts(Room { blocks: 1, files: 1 }, &[added])).unwrap();
        let line = format!("demo /tmp/a\\040b tmpfs {options},mode=700{owner},inode64 0 0");
        prop_assert_eq!(table.lines().last(), Some(line.as_str()));
    }
}

proptest! {
    /// 起動のときからある所を繋いだ行は、元の行の種類と装置を持ち、置き場所の中の名前と繋いだ先を持つ。
    #[test]
    fn a_bound_mount_repeats_the_line_of_its_filesystem(id in 1_u32..1000, under in 1_u32..1000, which in 0_usize..5) {
        let built = [Builtin::Root, Builtin::System, Builtin::Processes, Builtin::Devices, Builtin::Shared];
        let listed = [Mount::Root, Mount::System, Mount::Processes, Mount::Devices, Mount::Shared];
        let (Some(&built), Some(&mount)) = (built.get(which), listed.get(which)) else { return Err(TestCaseError::fail("番号が外れた")) };
        let room = Room { blocks: 8, files: 2 };
        let original = String::from_utf8(mount_info(room, &started())).unwrap();
        let original: Vec<&str> = original.lines().find(|line| line.split(' ').nth(2) == Some(format!("0:{}", mount.device()).as_str())).map(|line| line.split(' ').collect()).unwrap();
        let added = Added { id, under: Some(under), contents: Contents::Built(built), root: b"/sub", point: b"/to", settings: Settings { nodev: true, ..Settings::default() } };
        let text = String::from_utf8(mount_info(room, &[added])).unwrap();
        let line: Vec<&str> = text.lines().last().unwrap().split(' ').collect();
        let (number, parent) = (listed_number(id).to_string(), listed_number(under).to_string());
        let mut expected = vec![number.as_str(), parent.as_str(), original[2], "/sub", "/to", "rw,nodev,relatime"];
        expected.extend_from_slice(&original[6..]);
        prop_assert_eq!(line, expected);
    }
}
