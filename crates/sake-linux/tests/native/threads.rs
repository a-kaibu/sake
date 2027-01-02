//! `/proc` に見えるスレッドと、番号 1 のプロセス。

use sake_testkit::linux;

use super::place;

#[test]
fn thread_directories_match_linux() {
    let place = place(linux::CAUGHT).unwrap();
    for scene in ["thread_directories", "thread_directories_ended"] {
        place.compare(&[scene], &[]).unwrap();
    }
}

#[test]
fn process_one_matches_linux() {
    place(linux::CAUGHT).unwrap().compare(&["process_one"], &[]).unwrap();
}

#[test]
fn process_files_match_linux() {
    place(linux::CAUGHT).unwrap().compare(&["process_files"], &[]).unwrap();
}

#[test]
fn sysv_listings_match_linux() {
    place(linux::CAUGHT).unwrap().compare(&["listings"], &[]).unwrap();
}

#[test]
fn descriptor_details_match_linux() {
    place(linux::CAUGHT).unwrap().compare(&["descriptor_info"], &[]).unwrap();
}

#[test]
fn lock_listing_matches_linux() {
    place(linux::CAUGHT).unwrap().compare(&["lock_listing"], &[]).unwrap();
}

#[test]
fn arch_prctl_matches_linux() {
    place(linux::CAUGHT).unwrap().compare(&["arch_prctl"], &[]).unwrap();
}

#[test]
fn kernel_log_matches_linux() {
    place(linux::CAUGHT).unwrap().compare(&["kernel_log"], &[]).unwrap();
}

#[test]
fn system_tree_matches_linux() {
    place(linux::CAUGHT).unwrap().compare(&["system_tree"], &[]).unwrap();
}

#[test]
fn ipc_limits_match_linux() {
    place(linux::CAUGHT).unwrap().compare(&["ipc_limits"], &[]).unwrap();
}
