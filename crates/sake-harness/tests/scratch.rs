//! 一時ディレクトリ ([`sake_harness::Scratch`]) を並べて作っても、互いに重ならず、落としたら消える。

use std::collections::BTreeSet;
use std::path::PathBuf;

use sake_harness::Scratch;

/// 多くのスレッドが同時に同じ名札で作っても、同時に持つものは全て違うディレクトリで、落とすと全て消える。
#[test]
fn concurrent_scratches_never_share_a_directory() {
    const THREADS: usize = 32;
    const EACH: usize = 8;
    let barrier = std::sync::Barrier::new(THREADS);
    let made: Vec<Vec<Scratch>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    let held: Vec<Scratch> = (0..EACH).map(|_| Scratch::new("race").unwrap()).collect();
                    // 持っている間は在り、中に書いたものは自分だけが見る。
                    for (at, scratch) in held.iter().enumerate() {
                        std::fs::write(scratch.join("own"), at.to_le_bytes()).unwrap();
                    }
                    for (at, scratch) in held.iter().enumerate() {
                        assert_eq!(std::fs::read(scratch.join("own")).unwrap(), at.to_le_bytes());
                    }
                    held
                })
            })
            .collect();
        workers.into_iter().map(|worker| worker.join().unwrap()).collect()
    });
    let held: Vec<Scratch> = made.into_iter().flatten().collect();
    let all: Vec<PathBuf> = held.iter().map(|scratch| scratch.path().to_path_buf()).collect();
    let distinct: BTreeSet<&PathBuf> = all.iter().collect();
    assert_eq!(distinct.len(), THREADS * EACH);
    assert!(all.iter().all(|dir| dir.is_dir()));
    drop(held);
    assert!(all.iter().all(|dir| !dir.exists()), "落としたのに残った");
}

/// 前の走りが残した名前は飛ばし、残したものには触れない。
#[test]
fn leftover_names_are_skipped_and_kept() {
    let parent = Scratch::new("parent").unwrap();
    let pid = std::process::id();
    for n in 0..5 {
        let old = parent.join(format!("sake-old-{pid}-{n}"));
        std::fs::create_dir(&old).unwrap();
        std::fs::write(old.join("keep"), b"x").unwrap();
    }
    let fresh = Scratch::under(parent.path(), "old").unwrap();
    assert_eq!(fresh.path(), parent.join(format!("sake-old-{pid}-5")));
    drop(fresh);
    for n in 0..5 {
        assert_eq!(std::fs::read(parent.join(format!("sake-old-{pid}-{n}")).join("keep")).unwrap(), b"x");
    }
}

/// 作れない親の下では、誤りを返す (名前を探し続けない)。
#[test]
fn a_missing_parent_is_an_error() {
    let parent = Scratch::new("gone").unwrap();
    let missing = parent.join("missing");
    let error = Scratch::under(&missing, "x").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}
