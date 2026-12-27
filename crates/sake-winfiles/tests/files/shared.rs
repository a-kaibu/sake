//! 同じ中身を二つの名前で持つ表の一手。

use super::*;

/// 名前を二つ持つファイルへの操作。`bool` は二つの名前のどちらを使うか。
#[derive(Clone, Debug)]
pub(super) enum Shared {
    Marked(bool, u32),
    Opened(bool, u64),
    Locked(usize, u64, u64, bool),
    Written(usize, u64, u64),
    Timed(usize, u64, u64),
    Closed(usize),
}

pub(super) fn shared() -> impl Strategy<Value = Shared> {
    prop_oneof![
        (any::<bool>(), 0u32..0x40).prop_map(|(other, bits)| Shared::Marked(other, bits)),
        (any::<bool>(), 0u64..64).prop_map(|(other, len)| Shared::Opened(other, len)),
        (0usize..6, 0u64..8, 1u64..8, any::<bool>()).prop_map(|(at, start, len, exclusive)| Shared::Locked(at, start, len, exclusive)),
        (0usize..6, 0u64..32, 1u64..64).prop_map(|(at, done, now)| Shared::Written(at, done, now)),
        (0usize..6, 1u64..64, 1u64..64).prop_map(|(at, written, now)| Shared::Timed(at, written, now)),
        (0usize..6).prop_map(Shared::Closed),
    ]
}

/// `op` を、`one` か `two` の名前で行う。開いたファイルの鍵は `keys` に足す。
pub(super) fn shared_step(files: &mut Files, keys: &mut Vec<FileKey>, (one, two): (&FoldedPath, &FoldedPath), op: &Shared) {
    let name = |other: bool| if other { two } else { one };
    let key = |at: usize| keys.get(at).copied();
    match *op {
        Shared::Marked(other, bits) => files.mark(name(other).clone(), Marks::File(Attributes::set(bits))),
        Shared::Opened(other, len) => {
            let len = files.known_length(name(other)).unwrap_or(len);
            let opening = Opening { access: Access { read: true, write: true, delete: false, attributes: true, security: SecurityRights::NONE }, share: Share::ALL, vanishes: false };
            keys.push(files.insert(FileToken(0), name(other).clone(), opening, len));
        }
        Shared::Locked(at, start, len, exclusive) => {
            if let Some(key) = key(at) {
                files.lock(key, Span::new(sake_geom::Span { start, len }).unwrap(), if exclusive { Hold::Exclusive } else { Hold::Shared });
            }
        }
        Shared::Written(at, done, now) => {
            if let Some(key) = key(at) {
                files.begin(key);
                files.end_at(key, sake_geom::Span { start: 0, len: done }, Some(now), true, &mut Closes::default());
            }
        }
        Shared::Timed(at, written, now) => {
            if let Some(key) = key(at) {
                files.set_times(key, Wishes { created: Wish::Leave, accessed: Wish::Leave, written: Wish::Set(written) }, now);
            }
        }
        Shared::Closed(at) => {
            if let Some(key) = key(at) {
                drop(files.close(key, &mut Closes::default()));
            }
        }
    }
}

/// 中身ごとの状態 (属性・長さ・錠・時刻) が、名前 `name` から見て `alone` の名前 `lone` と同じ。
pub(super) fn same_content(files: &mut Files, name: &FoldedPath, alone: &mut Files, lone: &FoldedPath) -> Result<(), TestCaseError> {
    prop_assert_eq!(files.marks(name, &mut Closes::default()), alone.marks(lone, &mut Closes::default()));
    prop_assert_eq!(files.known_length(name), alone.known_length(lone));
    for start in 0..16 {
        let span = Span::new(sake_geom::Span { start, len: 1 }).unwrap();
        for usage in [Usage::Read, Usage::Write] {
            prop_assert_eq!(files.locked(name, span, usage), alone.locked(lone, span, usage));
        }
    }
    let (seen, expected) = (files.stamp(name, 100), alone.stamp(lone, 100));
    prop_assert_eq!((seen.created, seen.written), (expected.created, expected.written));
    Ok(())
}
