use sake_files::Links;
use super::*;

#[test]
fn a_program_starts_in_an_empty_directory() {
    let disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
    let shown = disk.files.stat_current().unwrap();
    // (tmpfs の空のディレクトリの大きさは 40 バイト: `.` と `..` で 20 ずつ)
    assert_eq!((shown.mode, shown.links, shown.size, shown.owner), (0o755, 2, 40, sake_files::Identity { user: 7, group: 8 }));
    assert_eq!(disk.files.open_between(0..=i32::MAX), [0, 1, 2]);
}

proptest::proptest! {
    #[test]
    fn the_resolver_is_told(last in 1u8..) {
        let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
        let told = format!("nameserver 192.0.2.{last}\n");
        disk.resolve_with(told.as_bytes()).unwrap();
        let how = sake_files::Open { access: Access::Read, status: sake_files::Status::NONE, create: sake_files::Create::No, link: sake_files::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
        let fd = disk.files.open(sake_files::Path::here(b"/etc/resolv.conf"), how).unwrap();
        let mut read = [0; 64];
        let count = disk.files.read(fd, &mut read).unwrap();
        proptest::prop_assert_eq!(read.get(..count), Some(told.as_bytes()));
    }
}

#[test]
fn the_users_are_named() {
    let identity = Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 };
    let mut disk = home(identity, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
    for (path, expected) in [(&b"/etc/passwd"[..], "root:x:0:0:root:/root:/bin/sh\nsake:x:7:8:sake:/home/sake:/bin/sh\n"), (b"/etc/group", "root:x:0:\nsake:x:8:\n"), (b"/etc/hosts", "127.0.0.1\tlocalhost\n127.0.1.1\tsake\n")] {
        let how = sake_files::Open { access: Access::Read, status: sake_files::Status::NONE, create: sake_files::Create::No, link: sake_files::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
        let fd = disk.files.open(sake_files::Path::here(path), how).unwrap();
        let mut read = [0; 128];
        let count = disk.files.read(fd, &mut read).unwrap();
        assert_eq!(read.get(..count), Some(expected.as_bytes()));
    }
    // (syslog は動いていないので、その口は無い)
    let socket = disk.files.socket(sake_files::SocketKind::Datagram, sake_files::Status::NONE, false).unwrap();
    assert_eq!(disk.files.connect(socket, sake_files::SocketName::File(b"/dev/log")), Err(sake_files::Failure::Refused(sake_files::Refusal::NoEntry)));
}

#[test]
fn a_shared_temporary_directory_is_there() {
    let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"/tmp/x/guest", contents: b"x" }).unwrap();
    let shown = disk.files.stat(sake_files::Path::here(b"/tmp"), Links::Follow).unwrap();
    assert_eq!((shown.mode, shown.owner), (0o1777, SYSTEM));
}

#[test]
fn a_directory_for_sockets_is_shared() {
    let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
    disk.host_directory(b"/tmp/.X11-unix").unwrap();
    let shown = disk.files.stat(sake_files::Path::here(b"/tmp/.X11-unix"), Links::Follow).unwrap();
    assert_eq!((shown.mode, shown.owner), (0o1777, SYSTEM));
}

#[test]
fn a_program_is_at_the_name_it_was_called_by() {
    let shown = |name: &CStr| {
        let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name, contents: b"x" }).unwrap();
        String::from_utf8(disk.files.link_target(sake_files::Path::here(b"/proc/self/exe")).unwrap().into_owned()).unwrap()
    };
    assert_eq!([c"guest", c"../x/guest", c"/opt/a//guest", c"/home/sake/guest"].map(shown), ["/bin/guest", "/bin/guest", "/opt/a/guest", "/home/sake/guest"]);
}

#[test]
fn files_keep_the_time_of_the_last_tick() {
    let at = |nanos| stamp(WallClock::from_unix_time(core::time::Duration::from_nanos(nanos), -540));
    assert_eq!(at(0), Time::default());
    assert_eq!(at(3_999_900), Time::default());
    assert_eq!(at(4_000_000), Time { seconds: 0, nanos: 4_000_000 });
    assert_eq!(at(1_008_000_100), Time { seconds: 1, nanos: 8_000_000 });
    assert_eq!(stamp(WallClock { utc: 0, bias: 60 }), Time::default());
}

#[test]
fn the_host_puts_folders_programs_and_links() {
    proptest::proptest!(|(names in proptest::collection::btree_set("[a-z]{1,8}", 1..5), contents in proptest::collection::vec(proptest::num::u8::ANY, 0..64))| {
        let identity = Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 };
        let mut disk = home(identity, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
        for name in &names {
            let folder = format!("/usr/{name}");
            disk.host_put(folder.as_bytes(), Hosted::Folder(Stamp::Now)).unwrap();
            disk.host_put(folder.as_bytes(), Hosted::Folder(Stamp::Now)).unwrap();
            let file = format!("{folder}/file");
            disk.host_put(file.as_bytes(), Hosted::Program(&contents, Stamp::Now)).unwrap();
            proptest::prop_assert!(disk.host_put(file.as_bytes(), Hosted::Program(&contents, Stamp::Now)).is_err());
            proptest::prop_assert!(disk.host_put(file.as_bytes(), Hosted::Folder(Stamp::Now)).is_err());
            let link = format!("/usr/{name}.link");
            disk.host_put(link.as_bytes(), Hosted::Link(file.as_bytes(), Stamp::Now)).unwrap();
            let shown = disk.files.stat(sake_files::Path::here(link.as_bytes()), Links::Follow).unwrap();
            proptest::prop_assert_eq!((shown.mode, usize::try_from(shown.size).unwrap(), shown.owner), (0o755, contents.len(), SYSTEM));
            proptest::prop_assert_eq!(disk.files.link_target(sake_files::Path::here(link.as_bytes())).unwrap().into_owned(), file.into_bytes());
        }
    });
}

#[test]
fn a_lent_library_is_read_from_the_host() {
    use sake_files::store::Borrowed;
    let identity = Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 };
    let mut disk = home_outside(identity, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }, vec![b"library".to_vec()]).unwrap();
    disk.host_lend(b"/usr/lib/a.so", Borrowed { key: sake_files::store::Key(0), size: 7 }, Stamp::Now).unwrap();
    assert!(disk.host_lend(b"/usr/lib/a.so", Borrowed { key: sake_files::store::Key(0), size: 7 }, Stamp::Now).is_err());
    let how = sake_files::Open { access: sake_files::Access::Read, status: sake_files::Status::NONE, create: sake_files::Create::No, link: sake_files::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
    let fd = disk.files.open(sake_files::Path::here(b"/usr/lib/a.so"), how).unwrap();
    let mut out = [0u8; 16];
    assert_eq!(disk.files.read(fd, &mut out).unwrap(), 7);
    assert_eq!(&out[..7], b"library");
    let shown = disk.files.stat(sake_files::Path::here(b"/usr/lib/a.so"), sake_files::Links::Follow).unwrap();
    assert_eq!((shown.size, shown.mode, shown.owner), (7, 0o755, SYSTEM));
}
