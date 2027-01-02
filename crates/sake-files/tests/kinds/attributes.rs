//! 拡張属性の出し入れ。

use sake_files::Links;
use super::*;

pub(super) const NAMES: [&[u8]; 3] = [b"user.a", b"user.bb", b"user.c"];

/// 置くか除く一回の操作。
#[derive(Clone, Debug)]
pub(super) enum Change {
    Set { name: usize, value: Vec<u8>, create: bool, replace: bool },
    Remove { name: usize },
}

pub(super) fn change() -> impl Strategy<Value = Change> {
    let set = (0..NAMES.len(), prop::collection::vec(any::<u8>(), 0..8), any::<bool>(), any::<bool>()).prop_map(|(name, value, create, replace)| Change::Set { name, value, create, replace });
    prop_oneof![3 => set, 1 => (0..NAMES.len()).prop_map(|name| Change::Remove { name })]
}

/// 使う人の持つファイル `file` のある機械。
pub(super) fn with_file() -> Result<(Files<InMemory>, i32), Failure> {
    let mut files = files();
    let fd = files.open(Path::here(b"/file"), how(Access::Write, Create::Missing(0o600)))?;
    Ok((files, fd))
}

/// 置いてある属性の全て。
pub(super) fn held(files: &mut Files<InMemory>) -> Result<BTreeMap<Vec<u8>, Vec<u8>>, Failure> {
    let of = files.carrier(Path::here(b"/file"), Links::Follow)?;
    let names = files.attribute_names(&of)?;
    names.split(|byte| *byte == 0).filter(|name| !name.is_empty()).map(|name| Ok((name.to_vec(), files.attribute(&of, name)?.to_vec()))).collect()
}

proptest! {
    #[test]
    fn user_attributes_come_back(changes in prop::collection::vec(change(), 0..24)) {
        let (mut files, fd) = with_file().unwrap();
        let of = files.carrier(Path::here(b"/file"), Links::Follow).unwrap();
        let opened = files.carrier_open(fd).unwrap();
        let mut model: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        for change in changes {
            match change {
                Change::Set { name, value, create, replace } => {
                    let name = NAMES[name];
                    let wanted = if create && model.contains_key(name) {
                        Err(Refusal::Exists.into())
                    } else if replace && !model.contains_key(name) {
                        Err(Refusal::NoData.into())
                    } else {
                        model.insert(name.to_vec(), value.clone());
                        Ok(())
                    };
                    prop_assert_eq!(files.set_attribute(&of, name, &value, Placing { create, replace }), wanted);
                }
                Change::Remove { name } => {
                    let name = NAMES[name];
                    let wanted = if model.remove(name).is_some() { Ok(()) } else { Err(Refusal::NoData.into()) };
                    prop_assert_eq!(files.remove_attribute(&of, name), wanted);
                }
            }
            prop_assert_eq!(held(&mut files), Ok(model.clone()));
            // (開いたものと名前は、同じ属性を見る)
            prop_assert_eq!(files.attribute_names(&opened), files.attribute_names(&of));
        }
    }

    #[test]
    fn a_refused_change_keeps_the_value(name in prop_oneof![Just(&b"user."[..]), Just(&b"trusted.a"[..]), Just(&b"security.a"[..]), Just(&b"system.other"[..]), Just(&b"other.a"[..])]) {
        let (mut files, _) = with_file().unwrap();
        let of = files.carrier(Path::here(b"/file"), Links::Follow).unwrap();
        files.set_attribute(&of, b"user.a", b"kept", Placing { create: false, replace: false }).unwrap();
        let before = held(&mut files).unwrap();
        let placed = files.set_attribute(&of, name, b"x", Placing { create: false, replace: false });
        let removed = files.remove_attribute(&of, name);
        prop_assert_eq!((placed.is_err(), removed.is_err()), (true, true));
        prop_assert_eq!(held(&mut files), Ok(before));
    }
}

proptest! {
    #[test]
    fn a_watched_counter_is_told_after_each_addition(added in prop::collection::vec(0_u64..3, 0..8), edge in any::<bool>()) {
        let mut files = files();
        let counter = files.counter(0, Counting::Whole, Status::NONE, false).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
        let epoll = files.epoll_open(false).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
        let watch = Watch { epoll, fd: counter };
        prop_assert_eq!(files.is_epoll(epoll), Ok(true));
        prop_assert_eq!(files.is_epoll(counter), Ok(false));
        prop_assert_eq!(files.watchable(counter), Ok(Watchable::Yes));
        prop_assert_eq!(files.watchable(epoll), Ok(Watchable::Unheld));
        let bits = |happening: Happening| u32::from(matches!(happening, Happening::Held { ready, .. } if ready.read));
        let interest = Interest { events: 1 | if edge { 1 << 31 } else { 0 }, data: 7 };
        prop_assert_eq!(files.epoll_set(watch, interest, bits), Ok(()));
        prop_assert_eq!(files.epoll_holds(watch), Ok(true));
        let mut held = 0_u64;
        for value in added {
            prop_assert_eq!(files.add_count(counter, value), Ok(()));
            held = held.saturating_add(value);
            prop_assert_eq!(files.epoll_pending(epoll, bits), Ok(held > 0));
            let told = files.epoll_harvest(epoll, 4, bits).map_err(|failure| TestCaseError::fail(format!("{failure:?}")))?;
            let expected: Vec<Interest> = if held > 0 { vec![Interest { events: 1, data: 7 }] } else { Vec::new() };
            prop_assert_eq!(told, expected);
            prop_assert_eq!(files.epoll_pending(epoll, bits), Ok(held > 0 && !edge));
        }
        prop_assert_eq!(files.epoll_delete(watch), Ok(()));
        prop_assert_eq!(files.epoll_holds(watch), Ok(false));
    }
}
