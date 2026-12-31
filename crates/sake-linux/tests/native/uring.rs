//! io_uring の場面。

use super::*;

/// io_uring の輪を作り、番号の列から取って、完了を並べる。
#[test]
fn rings_behave_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["rings"], &[]).unwrap();
}
