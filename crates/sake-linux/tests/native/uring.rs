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

#[test]
fn rings_talk_over_sockets_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_sockets"], &[]).unwrap();
}

/// 要求を出したスレッドが終わっても、待つ要求は起こされるまで残り、起こされると取り消される。
#[test]
fn ring_requests_of_ended_threads_are_canceled() {
    place(linux::PROCESS).unwrap().compare(&["ring_orphans"], &[]).unwrap();
    place(linux::PROCESS).unwrap().compare(&["ring_chain_orphans"], &[]).unwrap();
}

/// 終わることの無い操作は、誤った答えを返さずに止まる。
#[test]
fn a_ring_operation_that_would_wait_stops_the_run() {
    let seen = only_on_sake("ring_blocks").unwrap();
    assert!(matches!(&seen.end, Finish::Other(end) if end.contains("RingBlocked")), "{seen:?}");
}

/// 輪の完了を eventfd に知らせる登録。
#[test]
fn rings_signal_event_counters_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_events"], &[]).unwrap();
}

/// 記述子の登録と、枠の番号を指す要求。
#[test]
fn rings_use_registered_files_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_files"], &[]).unwrap();
}

/// バッファの登録と、固定の読み書き。
#[test]
fn rings_use_registered_buffers_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_buffers"], &[]).unwrap();
}

/// 連ねた要求 (link と hardlink)。
#[test]
fn rings_link_requests_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_links"], &[]).unwrap();
}

/// `MSG_WAITALL` の受け (システムコールと輪)。
#[test]
fn rings_receive_everything_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_waitall"], &[]).unwrap();
}

/// 何度も答える要求 (時間切れと受け付け)。
#[test]
fn rings_answer_repeatedly_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_multi"], &[]).unwrap();
}

/// 何度も答える poll。
#[test]
fn rings_watch_repeatedly_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_watch"], &[]).unwrap();
}

#[test]
fn rings_choose_provided_buffers_like_linux() {
    place(linux::PROCESS).unwrap().compare(&["ring_provided"], &[]).unwrap();
}
