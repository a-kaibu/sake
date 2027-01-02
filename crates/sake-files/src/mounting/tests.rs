use proptest::prelude::*;

use crate::placed::tests::{OWNER, files, succeeded};
use crate::store::Store;
use crate::{Detaching, Files, Hosted, Identity, Links, Locking, MountFlags, Path, Process, Recursion, Refusal, Replace, Stamp, Temporary};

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
        prop_assert_eq!(listed, vec![b"/".to_vec(), b"/over".to_vec()]);
        prop_assert_eq!(succeeded(files.attachments(first))?.len(), 1);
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

/// bind した所は同じものを指し、`..` は繋いだ先の側に上がる。中の繋ぎは `Recursive` のときだけ写る。
#[test]
fn a_bound_directory_shows_the_same_files() {
    for recursion in [Recursion::Single, Recursion::Recursive] {
        let mut files = files();
        for name in [&b"/from"[..], b"/from/inner", b"/to", b"/to/under"] {
            files.make_directory(Path::here(name), 0o755).expect("作れる");
        }
        files.mount_temporary(Path::here(b"/from/inner"), b"none", temporary()).expect("繋げる");
        files.make_directory(Path::here(b"/from/inner/deep"), 0o755).expect("作れる");
        files.bind_mount(Path::here(b"/from"), Path::here(b"/to/under"), recursion).expect("繋げる");
        files.make_directory(Path::here(b"/to/under/made"), 0o755).expect("作れる");
        assert!(there(&mut files, b"/from/made"));
        assert_eq!(there(&mut files, b"/to/under/inner/deep"), recursion == Recursion::Recursive);
        files.enter(Path::here(b"/to/under/inner")).expect("入れる");
        files.enter(Path::here(b"..")).expect("上がれる");
        assert_eq!(files.current(), Ok(b"/to/under".to_vec()));
        files.enter(Path::here(b"..")).expect("上がれる");
        assert_eq!(files.current(), Ok(b"/to".to_vec()));
        // (繋いだ所の中からは、名前を外へ移せない)
        assert_eq!(files.rename(Path::here(b"under/made"), Path::here(b"moved"), Replace::Over), Err(Refusal::CrossDevice.into()));
        let listed: Vec<Vec<u8>> = files.attachments(files.current_process()).expect("並ぶ").into_iter().map(|attached| attached.point).collect();
        let expected: &[&[u8]] = if recursion == Recursion::Recursive { &[b"/", b"/from/inner", b"/to/under", b"/to/under/inner"] } else { &[b"/", b"/from/inner", b"/to/under"] };
        assert_eq!(listed, expected);
        files.audit().expect("合っている");
        // (外した後も、写した元は残る)
        files.unmount(Path::here(b"under"), Links::Follow, Detaching::Lazy).expect("外せる");
        assert!(there(&mut files, b"/from/made") && there(&mut files, b"/from/inner/deep"));
        assert!(!there(&mut files, b"/to/under/made"));
        files.audit().expect("合っている");
    }
}

/// `/` を写すと、中に繋いだ `/sys` と `/proc` は、まとめて写すときだけ付いてくる。
#[test]
fn the_volumes_under_a_tree_follow_a_recursive_bind() {
    for recursion in [Recursion::Single, Recursion::Recursive] {
        let mut files = files();
        files.show_processes(Identity { user: 0, group: 0 }).expect("置ける");
        files.make_directory(Path::here(b"/to"), 0o755).expect("作れる");
        files.bind_mount(Path::here(b"/"), Path::here(b"/to"), recursion).expect("写せる");
        let followed = recursion == Recursion::Recursive;
        assert!(there(&mut files, b"/to/proc") && there(&mut files, b"/to/sys"));
        assert_eq!(there(&mut files, b"/to/proc/version"), followed);
        assert_eq!(there(&mut files, b"/to/sys/devices"), followed);
        let listed: Vec<Vec<u8>> = files.attachments(files.current_process()).expect("並ぶ").into_iter().map(|attached| attached.point).collect();
        let expected: &[&[u8]] = if followed { &[b"/", b"/sys", b"/proc", b"/to", b"/to/sys", b"/to/proc"] } else { &[b"/", b"/sys", b"/proc", b"/to"] };
        assert_eq!(listed, expected);
        files.audit().expect("合っている");
    }
}

/// 名前空間の根を繋いだ所に差し替えると、今までの根は指した所に移り、根に居た者は新しい根に移る。
#[test]
fn pivot_root_swaps_the_root_of_the_namespace() {
    let mut files = files();
    files.make_directory(Path::here(b"/new"), 0o755).expect("作れる");
    files.make_directory(Path::here(b"/other"), 0o755).expect("作れる");
    files.mount_temporary(Path::here(b"/new"), b"new", temporary()).expect("繋げる");
    files.make_directory(Path::here(b"/new/old"), 0o755).expect("作れる");
    files.make_directory(Path::here(b"/new/inside"), 0o755).expect("作れる");
    // (根の繋ぎどうしと、繋いだ所の根でない所は断る)
    assert_eq!(files.pivot_root(Path::here(b"/"), Path::here(b"/new")), Err(Refusal::Busy.into()));
    assert_eq!(files.pivot_root(Path::here(b"/new/old"), Path::here(b"/new/old")), Err(Refusal::Invalid.into()));
    assert_eq!(files.pivot_root(Path::here(b"/new"), Path::here(b"/other")), Err(Refusal::Busy.into()));
    files.mount_temporary(Path::here(b"/other"), b"other", temporary()).expect("繋げる");
    assert_eq!(files.pivot_root(Path::here(b"/new"), Path::here(b"/other")), Err(Refusal::Invalid.into()));
    files.unmount(Path::here(b"/other"), Links::Follow, Detaching::Idle).expect("外せる");
    files.pivot_root(Path::here(b"/new"), Path::here(b"/new/old")).expect("替えられる");
    assert!(there(&mut files, b"/inside"));
    assert!(there(&mut files, b"/old/new") && !there(&mut files, b"/old/new/inside"));
    let listed: Vec<Vec<u8>> = files.attachments(files.current_process()).expect("並ぶ").into_iter().map(|attached| attached.point).collect();
    assert_eq!(listed, [b"/old".to_vec(), b"/".to_vec()]);
    files.audit().expect("合っている");
    files.unmount(Path::here(b"/old"), Links::Follow, Detaching::Lazy).expect("外せる");
    assert!(!there(&mut files, b"/old/new"));
    files.audit().expect("合っている");
}

proptest! {
    /// 差し替えの後、繋いだ所にあったものは `/` の下に、今まで根にあったものは移した先の下に見える。
    #[test]
    fn pivot_root_moves_both_trees(outer in "[a-d]{1,3}", inner in "[a-d]{1,3}", kept in "[e-h]{1,3}", fresh in "[i-l]{1,3}") {
        let mut files = files();
        let point = format!("/new-{outer}");
        put(&mut files, point.as_bytes())?;
        put(&mut files, format!("/{kept}").as_bytes())?;
        succeeded(files.mount_temporary(Path::here(point.as_bytes()), b"new", temporary()))?;
        put(&mut files, format!("{point}/{fresh}").as_bytes())?;
        put(&mut files, format!("{point}/old-{inner}").as_bytes())?;
        succeeded(files.pivot_root(Path::here(point.as_bytes()), Path::here(format!("{point}/old-{inner}").as_bytes())))?;
        let (moved, left, carried) = (format!("/{fresh}"), format!("/{kept}"), format!("/old-{inner}/{kept}"));
        prop_assert!(there(&mut files, moved.as_bytes()));
        prop_assert!(!there(&mut files, left.as_bytes()));
        prop_assert!(there(&mut files, carried.as_bytes()));
        succeeded(files.audit())?;
    }
}

proptest! {
    /// 読み取り専用に付け直した繋ぎの中は、どの書き換えも断られ、中身は変わらない。外すと書ける。
    #[test]
    fn a_read_only_mount_refuses_changes(name in "[a-h]{1,4}", mode in 0_u16..0o777) {
        let mut files = files();
        put(&mut files, b"/over")?;
        succeeded(files.mount_temporary(Path::here(b"/over"), b"over", temporary()))?;
        let (kept, made) = (format!("/over/{name}"), format!("/over/{name}-new"));
        put(&mut files, kept.as_bytes())?;
        let read_only = MountFlags { read_only: true, ..MountFlags::default() };
        succeeded(files.remount(Path::here(b"/over"), read_only))?;
        let refused = Err(Refusal::ReadOnly.into());
        prop_assert_eq!(files.make_directory(Path::here(made.as_bytes()), 0o755), refused);
        prop_assert_eq!(files.remove_directory(Path::here(kept.as_bytes())), refused);
        prop_assert_eq!(files.rename(Path::here(kept.as_bytes()), Path::here(made.as_bytes()), Replace::Over), refused);
        prop_assert_eq!(files.set_mode(Path::here(kept.as_bytes()), mode), refused);
        prop_assert!(there(&mut files, kept.as_bytes()) && !there(&mut files, made.as_bytes()));
        succeeded(files.audit())?;
        succeeded(files.remount(Path::here(b"/over"), MountFlags::default()))?;
        put(&mut files, made.as_bytes())?;
    }
}
