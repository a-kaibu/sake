//! io_uring の場面。

use super::*;

/// 輪を作り、番号の列から取って、完了を並べる。
#[test]
fn rings_behave_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["rings"], &[]).unwrap();
}

/// io_uring の輪を通した読み書き・fsync・close。
#[test]
fn rings_move_bytes_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_moves"], &[]).unwrap();
}

/// 時間切れと、その取り消し・付け直し、`enter` の待ち。
#[test]
fn rings_time_out_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_times"], &[]).unwrap();
}

/// 使えるのを待つ要求と、取り消し。
#[test]
fn rings_poll_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_polls"], &[]).unwrap();
}

/// 待たないと終わらない操作は、誤った答えを返さずに止まる。
#[test]
fn a_ring_operation_that_would_wait_stops_the_run() {
    let seen = only_on_sake("ring_blocks").unwrap();
    assert!(matches!(&seen.end, Finish::Other(end) if end.contains("RingBlocked")), "{seen:?}");
}
