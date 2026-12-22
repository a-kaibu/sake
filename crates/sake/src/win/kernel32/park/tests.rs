//! 待つスレッドの列の試験: 並んだ順に取り出し、時間切れと終わったスレッドは列に残らない。

use super::{PARK_ALL, PARK_LOCK, PARK_ONE, Parked, Parking};
use kome::{AddrWidth, Kernel, Limits, PageSize, Start, ThreadId};

const LOCK: u32 = 0x1000;

/// 一つのプロセスの、違う `N` 個のスレッド。
pub(in crate::win) fn threads<const N: usize>() -> [ThreadId; N] {
    let mut kernel = Kernel::new(crate::host::Runs::default().next(), Limits::DEFAULT).unwrap().0;
    let process = kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0;
    std::array::from_fn(|_| kernel.create_thread(process, Start::Ready).unwrap().0)
}

fn line(waiting: &[(ThreadId, bool)]) -> Parking {
    let mut parking = Parking::default();
    parking.queues.insert(LOCK, waiting.iter().map(|&(thread, exclusive)| Parked { thread, exclusive }).collect());
    parking
}

fn taken(parking: &mut Parking, how: u32) -> Vec<ThreadId> {
    parking.take(LOCK, how).unwrap().into_iter().map(|parked| parked.thread).collect()
}

#[test]
fn waking_takes_threads_in_line() {
    let [a, b, c, d] = threads();
    let mut parking = line(&[(a, true), (b, false), (c, false), (d, true)]);
    assert_eq!(taken(&mut parking, PARK_LOCK), [a]);
    assert_eq!(taken(&mut parking, PARK_LOCK), [b, c]);
    assert_eq!(taken(&mut parking, PARK_LOCK), [d]);
    assert!(parking.queues.is_empty());
    assert_eq!(taken(&mut parking, PARK_ONE), []);
    let mut parking = line(&[(a, false), (b, false), (c, false)]);
    assert_eq!(taken(&mut parking, PARK_ONE), [a]);
    assert_eq!(taken(&mut parking, PARK_ALL), [b, c]);
    assert!(line(&[(a, false)]).take(LOCK, 3).is_err());
}

#[test]
fn a_thread_that_gives_up_leaves_the_line() {
    let [a, b] = threads();
    let mut parking = line(&[(a, false), (b, false)]);
    assert!(parking.leave(LOCK, a));
    assert!(!parking.leave(LOCK, a));
    assert!(parking.leave(LOCK, b));
    assert!(parking.queues.is_empty());
}

#[test]
fn an_ended_thread_leaves_every_line() {
    let [a, b] = threads();
    let mut parking = line(&[(a, false), (b, false)]);
    parking.queues.insert(LOCK + 4, [Parked { thread: a, exclusive: true }].into());
    assert_eq!(parking.forget(a), None);
    assert_eq!(parking.queues.len(), 1);
    assert_eq!(taken(&mut parking, PARK_ALL), [b]);
}
