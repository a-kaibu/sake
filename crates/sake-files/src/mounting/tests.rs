use proptest::prelude::*;

use crate::placed::tests::{OWNER, files, succeeded};
use crate::store::Store;
use crate::{Detaching, Files, Hosted, Identity, Links, Locking, MountFlags, Path, Process, Refusal, Stamp, Temporary};

fn temporary() -> Temporary {
    Temporary { owner: Identity { user: 0, group: 0 }, mode: 0o1777, flags: MountFlags::default() }
}

fn put<S: Store>(files: &mut Files<S>, path: &[u8]) -> Result<(), TestCaseError> {
    succeeded(files.make_directory(Path::here(path), 0o755))
}

fn there<S: Store>(files: &mut Files<S>, path: &[u8]) -> bool {
    files.stat(Path::here(path), Links::Follow).is_ok()
}

proptest! {
    /// 繋ぐと外すを繰り返すと、見える中身は繋ぎの段の列 (遅いモデル) の一番上の段と同じになる。
    #[test]
    fn mounting_hides_and_unmounting_shows_again(steps in prop::collection::vec(0..3_u8, 1..24)) {
        let mut files = files();
        succeeded(files.host_put(b"/over", OWNER, Hosted::Folder(Stamp::Now)))?;
        succeeded(files.host_put(b"/over/base", OWNER, Hosted::Program(b"", Stamp::Now)))?;
        // (段ごとの、その段に作ったファイルの番号)
        let mut levels: Vec<Vec<usize>> = vec![Vec::new()];
        let mut made = 0_usize;
        for step in steps {
            match step {
                0 => {
                    succeeded(files.mount_temporary(Path::here(b"/over"), b"none", temporary()))?;
                    levels.push(Vec::new());
                }
                1 => {
                    let answer = files.unmount(Path::here(b"/over"), Links::Follow, Detaching::Idle);
                    if levels.len() > 1 {
                        succeeded(answer)?;
                        levels.pop();
                    } else {
                        prop_assert_eq!(answer, Err(Refusal::Invalid.into()));
                    }
                }
                _ => {
                    let name = format!("/over/{made}");
                    put(&mut files, name.as_bytes())?;
                    if let Some(level) = levels.last_mut() {
                        level.push(made);
                    }
                    made = made.saturating_add(1);
                }
            }
            let top = levels.last().cloned().unwrap_or_default();
            prop_assert_eq!(there(&mut files, b"/over/base"), levels.len() == 1);
            for number in 0..made {
                prop_assert_eq!(there(&mut files, format!("/over/{number}").as_bytes()), top.contains(&number));
            }
            succeeded(files.audit())?;
        }
    }

    /// 写した名前空間で繋いでも、元の名前空間の見え方は変わらない。使う者の居る所は、すぐには外せない。
    #[test]
    fn a_copied_space_changes_alone(lazy in any::<bool>()) {
        let mut files = files();
        succeeded(files.host_put(b"/over", OWNER, Hosted::Folder(Stamp::Now)))?;
        let first = files.current_process();
        let child = Process(first.0.saturating_add(1));
        succeeded(files.fork(child))?;
        succeeded(files.switch(child))?;
        succeeded(files.unshare_mounts(child, 7, Locking::Kept))?;
        succeeded(files.mount_temporary(Path::here(b"/over"), b"none", temporary()))?;
        put(&mut files, b"/over/inside")?;
        succeeded(files.enter(Path::here(b"/over")))?;
        succeeded(files.switch(first))?;
        prop_assert!(!there(&mut files, b"/over/inside"));
        // (並ぶのは、繋いだ名前空間のプロセスからだけ)
        let listed: Vec<Vec<u8>> = succeeded(files.attachments(child))?.into_iter().map(|attached| attached.point).collect();
        prop_assert_eq!(listed, vec![b"/over".to_vec()]);
        prop_assert!(succeeded(files.attachments(first))?.is_empty());
        succeeded(files.switch(child))?;
        let detaching = if lazy { Detaching::Lazy } else { Detaching::Idle };
        let answer = files.unmount(Path::here(b"/over"), Links::Follow, detaching);
        if lazy {
            succeeded(answer)?;
            // (居る所からは、外した所の中身がまだ見える)
            prop_assert!(there(&mut files, b"inside"));
            prop_assert!(!there(&mut files, b"/over/inside"));
        } else {
            prop_assert_eq!(answer, Err(Refusal::Busy.into()));
        }
        succeeded(files.enter(Path::here(b"/")))?;
        succeeded(files.audit())?;
        succeeded(files.exit(first))?;
        succeeded(files.audit())?;
    }
}
