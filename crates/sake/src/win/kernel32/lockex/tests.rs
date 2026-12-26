//! 錠を待つスレッドの列の試験: 外れた錠は並んだ順に、掛けられるものの全てへ渡り、終わったスレッドは列に残らない。

use super::{LockWaits, Waiting};
use crate::host::{FileToken, HostPath};
use crate::svc::files::{Access, FileKey, Files, Hold, Opening, Share, Span};
use crate::win::threads::some_threads;
use kome::ThreadId;

fn opened(files: &mut Files, token: u64) -> FileKey {
    let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share::ALL, vanishes: false };
    files.insert(FileToken(token), HostPath::new(Vec::new()).folded(), opening, 0)
}

fn line(waiting: &[(ThreadId, FileKey, u64, Hold)]) -> LockWaits {
    LockWaits(waiting.iter().map(|&(thread, key, start, hold)| Waiting { thread, key, span: Span::within(sake_geom::Span { start, len: 4 }), hold }).collect())
}

fn granted(waits: &mut LockWaits, files: &mut Files) -> Vec<ThreadId> {
    waits.grant(files).into_iter().map(|waiting| waiting.thread).collect()
}

#[test]
fn freed_locks_go_to_the_waiting_in_line() {
    let [a, b, c, d] = some_threads();
    let mut files = Files::default();
    let (one, two) = (opened(&mut files, 1), opened(&mut files, 2));
    assert!(files.lock(one, Span::within(sake_geom::Span { start: 0, len: 8 }), Hold::Exclusive));
    let mut waits = line(&[(a, two, 0, Hold::Shared), (b, two, 0, Hold::Exclusive), (c, two, 2, Hold::Shared), (d, two, 4, Hold::Exclusive)]);
    assert_eq!(granted(&mut waits, &mut files), []);
    assert!(files.unlock(one, Span::within(sake_geom::Span { start: 0, len: 8 })));
    // 排他の b は先に掛かった共有の a とぶつかって待ち続け、後ろの c と d は追い越す。
    assert_eq!(granted(&mut waits, &mut files), [a, c]);
    assert!(files.unlock(two, Span::within(sake_geom::Span { start: 2, len: 4 })));
    assert_eq!(granted(&mut waits, &mut files), [d]);
    assert!(files.unlock(two, Span::within(sake_geom::Span { start: 0, len: 4 })));
    assert_eq!(granted(&mut waits, &mut files), [b]);
}

#[test]
fn an_ended_thread_leaves_the_lock_line() {
    let [a, b] = some_threads();
    let mut files = Files::default();
    let key = opened(&mut files, 1);
    let mut waits = line(&[(a, key, 0, Hold::Shared)]);
    assert!(waits.waits_on(key));
    assert_eq!(waits.forget(b), None);
    assert_eq!(waits.forget(a), Some(key));
    assert_eq!(waits.forget(a), None);
    assert!(!waits.waits_on(key));
}
