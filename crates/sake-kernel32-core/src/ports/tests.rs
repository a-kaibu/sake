//! 完了ポートの状態の試験: 知らせを渡す順と、同時に動く数の上限。

use core::num::NonZeroU32;

use kome::{InstanceId, ObjectId, SignalMode, SignalSpec, ThreadId};
use proptest::prelude::*;

use super::{Handed, Packet, PortKey, Ports, releases};
use crate::status::Status;
use crate::testing;

fn signal() -> ObjectId {
    let (mut kernel, process) = testing::process();
    kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)).unwrap()
}

/// 互いに違う `N` 個のスレッドの識別。
fn some_threads<const N: usize>() -> [ThreadId; N] {
    core::array::from_fn(|number| ThreadId::saved(u32::try_from(number).unwrap(), NonZeroU32::MIN, InstanceId::new(1)))
}

const fn packet(key: u32) -> Packet {
    Packet { key, overlapped: 0, status: Status::Success, count: 0 }
}

fn post(ports: &mut Ports, port: PortKey, key: u32) -> Vec<ThreadId> {
    ports.ports.get_mut(&port).unwrap().packets.push_back(packet(key));
    ports.release(port)
}

/// 知らせを求め、無ければ待つ。
fn ask(ports: &mut Ports, thread: ThreadId, port: PortKey) -> Option<Packet> {
    let (got, _) = ports.ask(thread, port);
    if got.is_none() {
        ports.ports.get_mut(&port).unwrap().waiters.push(thread);
    }
    got
}

/// 上限 `limit` のポートで、`threads` が順に待つ。
fn waiting(limit: u32, threads: &[ThreadId]) -> (Ports, PortKey) {
    let mut ports = Ports::default();
    let port = ports.insert(limit, signal());
    for thread in threads {
        assert_eq!(ask(&mut ports, *thread, port), None);
    }
    (ports, port)
}

#[test]
fn the_newest_waiter_takes_the_packet() {
    let [a, b] = some_threads();
    assert!(Ports::default().idle());
    let (mut ports, port) = waiting(2, &[a, b]);
    assert!(!ports.idle());
    assert_eq!(post(&mut ports, port, 1), [b]);
    assert_eq!(post(&mut ports, port, 2), [a]);
    assert_eq!(ports.handed.remove(&b), Some(Handed::Packet(packet(1))));
    assert_eq!(ports.handed.remove(&a), Some(Handed::Packet(packet(2))));
    assert_eq!(post(&mut ports, port, 3), []);
    assert_eq!(ask(&mut ports, a, port), Some(packet(3)));
}

#[test]
fn a_full_port_waits_for_a_worker_to_block() {
    let [a, b] = some_threads();
    let (mut ports, port) = waiting(1, &[a, b]);
    assert_eq!(post(&mut ports, port, 1), [b]);
    assert_eq!(post(&mut ports, port, 2), []);
    assert_eq!(ports.stops(b), [a]);
    assert_eq!(ports.stops(b), []);
    // 待ちの解けたスレッドは、上限を越えても動く。
    ports.runs(b);
    assert_eq!(ports.ports.get(&port).unwrap().running, 2);
    // 次を求めたスレッドは、自分の分を空けてから受ける。
    assert_eq!(post(&mut ports, port, 3), []);
    assert_eq!(ports.ask(b, port), (None, vec![]));
    ports.runs(b);
    assert_eq!(ports.stops(a), []);
    assert_eq!(ports.ask(b, port), (Some(packet(3)), vec![]));
}

#[test]
fn an_ended_worker_makes_room() {
    let [a, b, c] = some_threads();
    let (mut ports, port) = waiting(1, &[c, b, a]);
    assert_eq!(post(&mut ports, port, 1), [a]);
    assert_eq!(post(&mut ports, port, 2), []);
    // 渡した知らせを受ける前に終わったスレッドの知らせは、次のスレッドが先に受ける。
    assert_eq!(ports.forget(a), [b]);
    assert_eq!(ports.handed.remove(&b), Some(Handed::Packet(packet(1))));
    assert_eq!(ports.forget(b), [c]);
    assert_eq!(ports.handed.remove(&c), Some(Handed::Packet(packet(2))));
    assert_eq!(ports.forget(c), []);
    assert!(ports.idle());
    assert_eq!(ports.forget(c), []);
}

#[test]
fn closing_wakes_every_waiter() {
    let [a, b] = some_threads();
    let (mut ports, port) = waiting(1, &[a, b]);
    assert_eq!(ports.remove(port), Some(vec![a, b]));
    assert_eq!(ports.handed.get(&a), Some(&Handed::Abandoned));
    assert_eq!(ports.handed.get(&b), Some(&Handed::Abandoned));
    assert!(ports.idle());
    assert_eq!(ports.remove(port), None);
}

#[test]
fn a_waiter_that_gives_up_runs_again() {
    let [a, b] = some_threads();
    let (mut ports, port) = waiting(1, &[a, b]);
    assert!(ports.leave(b, port));
    assert!(!ports.leave(b, port));
    // 動いているスレッドが上限に届いているので、待つスレッドには渡らない。
    assert_eq!(post(&mut ports, port, 1), []);
    assert_eq!(ports.stops(b), [a]);
}

proptest! {
    /// どの操作の後も、動いている数は動いている付いたスレッドの数で、渡せる知らせは残っていない。
    #[test]
    fn no_packet_waits_while_a_thread_may_run(limit in 1u32..4, steps in prop::collection::vec((0usize..4, 0u8..6), 0..64)) {
        let threads: [ThreadId; 4] = some_threads();
        let mut ports = Ports::default();
        let port = ports.insert(limit, signal());
        for (at, (thread, how)) in steps.into_iter().enumerate() {
            let thread = threads[thread];
            // 渡された知らせは、起きたスレッドが何かをする前に受け取る。終わるスレッドは受け取らずに終わることもある。
            if how < 4 && how > 0 {
                ports.handed.remove(&thread);
            }
            let waiting = ports.ports.get(&port).unwrap().waiters.contains(&thread);
            match how {
                0 => drop(post(&mut ports, port, u32::try_from(at).unwrap())),
                1 if !waiting => drop(ask(&mut ports, thread, port)),
                2 if !waiting => drop(ports.stops(thread)),
                3 if !waiting => ports.runs(thread),
                4 => drop(ports.forget(thread)),
                5 => drop(ports.leave(thread, port)),
                _ => {}
            }
            let state = ports.ports.get(&port).unwrap();
            let running = ports.workers.values().filter(|worker| worker.running).count();
            prop_assert_eq!(usize::try_from(state.running).unwrap(), running);
            prop_assert!(!releases(state.packets.len(), state.waiters.len(), state.running, state.limit));
        }
    }
}
