//! 知らせる順は、本物の Linux の inotify で測った順。

use crate::Links;
use super::{Entry, Notice};
use crate::store::InMemory;
use crate::tests::files;
use crate::{Access, Create, Files, Filled, Sought, LastLink, Open, Ownership, Path, Refusal, Replace, Stamp, Status, Time, Touch};

/// 知らせ一つを短く書く。
fn line(notice: &Notice) -> String {
    let text = |name: &[u8]| String::from_utf8_lossy(name).into_owned();
    match notice {
        Notice::Object { directory, under, change, .. } => {
            let under = under.as_ref().map_or_else(String::new, |under| format!(" {}{}", text(&under.name), if under.unlinked { "(消した)" } else { "" }));
            format!("{change:?}{}{under}", if *directory { " dir" } else { "" })
        }
        Notice::Entry { name, of_directory, entry, .. } => {
            let kind = match entry {
                Entry::Created => "Created",
                Entry::Removed => "Removed",
                Entry::MovedFrom { .. } => "MovedFrom",
                Entry::MovedTo { .. } => "MovedTo",
            };
            format!("{kind}{} {}", if *of_directory { " dir" } else { "" }, text(name))
        }
    }
}

fn told(files: &mut Files<InMemory>) -> Vec<String> {
    files.take_notices().iter().map(line).collect()
}

fn how(access: Access, create: Create, truncate: bool) -> Open {
    Open { access, status: Status::NONE, create, link: LastLink::Follow, truncate, directory: false, largest: None, close_on_exec: false, kept: 0 }
}

fn listening() -> Files<InMemory> {
    let mut files = files();
    files.keep_notices(true);
    files
}

#[test]
fn nothing_is_kept_while_nobody_listens() {
    let mut files = files();
    files.make_directory(Path::here(b"d"), 0o755).unwrap();
    assert!(told(&mut files).is_empty());
    files.keep_notices(true);
    files.make_directory(Path::here(b"e"), 0o755).unwrap();
    assert_eq!(told(&mut files), ["Created dir e"]);
    assert!(told(&mut files).is_empty());
    files.make_directory(Path::here(b"f"), 0o755).unwrap();
    files.keep_notices(false);
    assert!(told(&mut files).is_empty());
}

#[test]
fn reading_and_writing_are_told() {
    let mut files = listening();
    let fd = files.open(Path::here(b"a"), how(Access::ReadWrite, Create::Missing(0o644), false)).unwrap();
    assert_eq!(told(&mut files), ["Created a", "Opened a"]);
    files.write(fd, b"hello").unwrap();
    files.write(fd, b"").unwrap();
    assert_eq!(told(&mut files), ["Modified a"]);
    files.read_at(fd, &mut [0; 2], 0).unwrap();
    files.read(fd, &mut [0; 2]).unwrap();
    assert_eq!(told(&mut files), ["Accessed a"], "今の位置は終わりなので、読めたのは位置を決めた方だけ");
    files.read_through(fd).unwrap();
    files.written_through(fd).unwrap();
    files.resize_open(fd, 5).unwrap();
    assert_eq!(told(&mut files), ["Accessed a", "Modified a", "Modified a"]);
    files.close(fd).unwrap();
    assert_eq!(told(&mut files), ["Closed { wrote: true } a"]);
    let fd = files.open(Path::here(b"a"), how(Access::Write, Create::No, true)).unwrap();
    assert_eq!(told(&mut files), ["Opened a", "Modified a"]);
    files.close(fd).unwrap();
    let fd = files.open(Path::here(b"a"), how(Access::Path, Create::No, false)).unwrap();
    files.close(fd).unwrap();
    assert_eq!(told(&mut files), ["Closed { wrote: true } a"]);
}

#[test]
fn removing_a_name_tells_in_the_order_of_linux() {
    let mut files = listening();
    files.make_node(Path::here(b"f"), crate::Special::File, 0o644).unwrap();
    files.make_directory(Path::here(b"d"), 0o755).unwrap();
    told(&mut files);
    files.unlink(Path::here(b"f")).unwrap();
    assert_eq!(told(&mut files), ["Attributes", "Destroyed", "Removed f"]);
    files.remove_directory(Path::here(b"d")).unwrap();
    assert_eq!(told(&mut files), ["Destroyed dir", "Removed dir d"]);
    let fd = files.open(Path::here(b"o"), how(Access::Write, Create::New(0o644), false)).unwrap();
    told(&mut files);
    files.unlink(Path::here(b"o")).unwrap();
    assert_eq!(told(&mut files), ["Attributes", "Removed o"]);
    files.write(fd, b"1").unwrap();
    files.close(fd).unwrap();
    assert_eq!(told(&mut files), ["Modified o(消した)", "Closed { wrote: true } o(消した)", "Destroyed"]);
}

#[test]
fn renaming_over_a_name_tells_the_replaced_last() {
    let mut files = listening();
    for name in [b"p".as_slice(), b"q"] {
        files.make_node(Path::here(name), crate::Special::File, 0o644).unwrap();
    }
    told(&mut files);
    files.rename(Path::here(b"p"), Path::here(b"q"), Replace::Over).unwrap();
    assert_eq!(told(&mut files), ["MovedFrom p", "MovedTo q", "Attributes", "Moved", "Destroyed"]);
    files.link(Path::here(b"q"), Links::Keep, Path::here(b"r")).unwrap();
    assert_eq!(told(&mut files), ["Attributes", "Created r"]);
    files.rename(Path::here(b"q"), Path::here(b"r"), Replace::Over).unwrap();
    assert!(told(&mut files).is_empty(), "同じものの名前どうしは何もしない");
}

#[test]
fn changes_to_what_a_name_shows_are_told_under_the_name() {
    let mut files = listening();
    files.make_node(Path::here(b"f"), crate::Special::File, 0o644).unwrap();
    told(&mut files);
    files.set_mode(Path::here(b"f"), 0o600).unwrap();
    files.set_owner(Path::here(b"f"), Links::Follow, Ownership { user: Some(1000), group: None }).unwrap();
    files.resize(Path::here(b"f"), 0).unwrap();
    assert_eq!(told(&mut files), ["Attributes f", "Attributes f", "Modified f"]);
}

#[test]
fn setting_times_tells_what_was_asked() {
    let mut files = listening();
    files.make_node(Path::here(b"f"), crate::Special::File, 0o644).unwrap();
    told(&mut files);
    let at = Stamp::At(Time { seconds: 5, nanos: 0 });
    for (accessed, modified) in [(Stamp::Now, Stamp::Now), (at, Stamp::Keep), (Stamp::Keep, at), (Stamp::Keep, Stamp::Keep)] {
        files.touch(Path::here(b"f"), Links::Follow, Touch { accessed, modified }).unwrap();
    }
    assert_eq!(told(&mut files), ["Attributes f", "Accessed f", "Modified f"]);
}

#[test]
fn a_notifier_is_readable_when_filled() {
    let mut files = files();
    let (fd, id) = files.notifier_open(Status::NONE, false).unwrap();
    assert_eq!(files.notifier_of(fd), Ok(id));
    assert!(!files.ready(fd).unwrap().read);
    files.notifier_filled(id, Filled { readable: true, arrived: true });
    assert!(files.ready(fd).unwrap().read);
    assert_eq!(files.notifiers(), [id]);
    files.close(fd).unwrap();
    assert!(files.notifiers().is_empty());
}

#[test]
fn only_a_readable_file_is_watched() {
    let mut files = files();
    files.make_node(Path::here(b"f"), crate::Special::File, 0).unwrap();
    assert_eq!(files.watchable_file(Path::here(b"f"), Sought { follow: Links::Follow, only_directory: false }), Err(Refusal::Denied.into()));
    assert_eq!(files.watchable_file(Path::here(b"f"), Sought { follow: Links::Follow, only_directory: true }), Err(Refusal::NotDirectory.into()));
    files.make_directory(Path::here(b"d"), 0o755).unwrap();
    assert!(files.watchable_file(Path::here(b"d"), Sought { follow: Links::Follow, only_directory: true }).is_ok());
}

proptest::proptest! {
    #[test]
    fn a_watch_needs_the_right_to_read(mode in 0_u16..0o1000, only_directory: bool, directory: bool, follow in proptest::sample::select(vec![Links::Follow, Links::Keep])) {
        let mut files = files();
        if directory {
            files.make_directory(Path::here(b"f"), mode).unwrap();
        } else {
            files.make_node(Path::here(b"f"), crate::Special::File, mode).unwrap();
        }
        let answer = files.watchable_file(Path::here(b"f"), Sought { follow, only_directory }).map(|_| ());
        let expected = if only_directory && !directory {
            Err(Refusal::NotDirectory.into())
        } else if mode & 0o400 == 0 {
            Err(Refusal::Denied.into())
        } else {
            Ok(())
        };
        proptest::prop_assert_eq!(answer, expected);
    }

    #[test]
    fn only_a_notifier_answers_its_number(nonblock: bool, close_on_exec: bool, other in 3_i32..40) {
        let mut files = files();
        let status = if nonblock { Status::NONE.with(Status::NONBLOCK) } else { Status::NONE };
        let (fd, id) = files.notifier_open(status, close_on_exec).unwrap();
        proptest::prop_assert_eq!(files.notifier_of(fd), Ok(id));
        if other != fd {
            proptest::prop_assert_eq!(files.notifier_of(other), Err(Refusal::BadDescriptor.into()));
        }
    }
}
