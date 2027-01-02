//! 開いたものに起きていることを調べて、待っている要求の答えを置く。

use sake_files::store::Store;
use sake_files::{Heard, Holding, Ready};
use sake_guestmem::region::Region;
use sake_ordered::BTreeSet;
use sake_linux_core::uring::{Completion, Fired, Instants, Poll, Repeating, Woke};
use sake_process::space::Space;

use super::polling::{asked, unwatch};
use super::state::{Rings, Window};
use crate::calls::poll::seen::Seen;
use crate::disk::{Disk, Port};
use crate::end::{End, state};
use crate::input::{Input, Span};

/// `POLLERR`・`POLLHUP`・`POLLRDHUP`。頼まなくても答える。
const ALWAYS_TOLD: u16 = 0x2018;

/// 開いたものに起きていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sensed {
    /// `events` のうち起きたことと、いつも知らせること。
    pub(super) happened: u16,
    /// 待てるものか。
    pub(super) waitable: bool,
}

/// 開いたもの `description` に、`events` の何が起きているか。epoll は `None`。
///
/// # 契約
/// - 拒む: kome かホストの失敗なら `End`
/// - 後: `poll` と同じ旗 @test(uring::rings_poll_like_linux)
pub(super) fn sense<R: Region, S: Store, I: Input>(rings: &Rings, (space, disk, input): (&mut Space<'_, R>, &mut Disk<S>, &mut I), description: u64, events: u16) -> Result<Option<Sensed>, End> {
    let seen = |seen: Seen, arrival, waitable| Some(Sensed { happened: seen.returned(events, arrival), waitable });
    let nothing = crate::input::Arrival::Nothing;
    Ok(match disk.files.holding(description).map_err(crate::run::broken)? {
        Holding::Waitable(ready) => seen(Seen::File(ready), nothing, true),
        Holding::Counter(ready) => seen(Seen::Counter(ready), nothing, true),
        Holding::Plain(ready) => seen(Seen::File(ready), nothing, false),
        Holding::Outside(outside) => match Disk::<S>::port_of(outside) {
            Port::Input => seen(Seen::Input, input.wait(Some(Span::from_nanos(0))).map_err(End::Host)?, true),
            Port::Output(_) => seen(Seen::Output, nothing, true),
        },
        // (輪は、答えがあれば読め、要求の列に空きがあれば書ける)
        Holding::Ring(number) => seen(Seen::File(ring_readiness(rings, space, number)?), nothing, true),
        Holding::Epoll => None,
    })
}

/// 輪 `number` の様子。答えがあれば読め、要求の列に空きがあれば書ける。
///
/// # 契約
/// - 拒む: 輪が無いか、分け合うメモリに触れられなければ `End`
/// - 後: 列の頭と尾から決まる @test(uring::rings_are_waited_on_like_linux)
pub(in crate::calls) fn ring_readiness<R: Region>(rings: &Rings, space: &mut Space<'_, R>, number: u64) -> Result<Ready, End> {
    let instance = rings.get(number).ok_or(state("待たれている輪が無い"))?;
    let mut window = Window { space, number };
    Ok(Ready { read: instance.ring.ready(&mut window)? > 0, write: instance.ring.waiting(&mut window)? < instance.ring.layout().requests(), ended: false, unread: false, banded: false, shut: false, urgent: false })
}

/// 全ての輪の、時刻の来た時間切れと、使えるようになった要求の答えを置く。
///
/// # 契約
/// - 拒む: kome かホストの失敗なら `End`
/// - 後: 終わったものは待たない。終わったものがあれば `true` @test(uring::rings_time_out_like_linux) @test(uring::rings_poll_like_linux)
pub(crate) fn settle<R: Region, S: Store, I: Input>(rings: &mut Rings, (space, disk, input): (&mut Space<'_, R>, &mut Disk<S>, &mut I), now: Instants) -> Result<bool, End> {
    let mut progressed = false;
    let mut woken = Vec::new();
    for (number, instance) in rings.instances_mut() {
        let before = instance.timers.ended();
        progressed |= instance.expire((&mut Window { space: &mut *space, number }, &mut *disk), now)?;
        instance.flush_posts(&mut Window { space: &mut *space, number })?;
        progressed |= instance.timers.ended() != before;
        woken.append(&mut instance.woken);
        woken.extend(instance.timers.take_woken());
    }
    rings.note(woken);
    if rings.instances().any(|(_, instance)| instance.polls.newest_first().any(|poll| poll.repeating.is_some() && on_input(disk, poll))) {
        crate::calls::epoll::hear(disk, input)?;
    }
    // (放した開いたものが閉じれば、ほかの待ちが起きうるので、何も起きなくなるまで繰り返す)
    loop {
        stir_rings(rings, disk);
        let happened = look(rings, (&mut *space, &mut *disk, &mut *input))?;
        let moved = answer(rings, (&mut *space, &mut *disk), &happened)?;
        // (答えが置かれて並びの先頭が始められれば、出したスレッドが行う)
        let released = rings.instances_mut().fold(false, |released, (_, instance)| instance.release_held() | released);
        progressed |= moved | released;
        if !moved {
            return Ok(progressed);
        }
    }
}

/// 調べた要求を指す値 (輪の番号、開いたもの、待つこと、起こされ方) と、その様子。
type Seeing = ((u64, u64, u16, Option<Repeating>), Woke);

/// 答えを置いた輪を待つものを起こす。
fn stir_rings<S: Store>(rings: &mut Rings, disk: &mut Disk<S>) {
    for (number, instance) in rings.instances_mut() {
        if instance.ring.placed() != instance.stirred {
            instance.stirred = instance.ring.placed();
            disk.files.ring_posted(number);
        }
    }
}

/// 今調べる要求の、調べる訳。
#[derive(Clone, Copy)]
struct Looking {
    /// 起こされて調べるなら、その見張り。
    woken: Option<Heard>,
}

/// `poll` を今調べるなら、その訳。
fn to_look(poll: &Poll, heard: &[Heard], unchecked: &BTreeSet<i32>) -> Option<Looking> {
    let Some(Repeating { serial, .. }) = poll.repeating else { return (poll.then.is_none() || poll.orphaned).then_some(Looking { woken: None }) };
    let woken = heard.iter().find(|heard| heard.serial == serial).copied();
    (woken.is_some() || unchecked.contains(&serial)).then_some(Looking { woken })
}

/// 起こされた要求と、調べる必要のある要求の様子。
fn look<R: Region, S: Store, I: Input>(rings: &mut Rings, (space, disk, input): (&mut Space<'_, R>, &mut Disk<S>, &mut I)) -> Result<Vec<Seeing>, End> {
    let mut noted = Vec::new();
    for (number, instance) in rings.instances_mut() {
        noted.push((number, disk.files.ring_woken(number), std::mem::take(&mut instance.unchecked)));
    }
    let mut happened = Vec::new();
    for (number, heard, unchecked) in &noted {
        let Some(instance) = rings.get(*number) else { continue };
        for poll in instance.polls.newest_first() {
            let Some(Looking { woken }) = to_look(poll, heard, unchecked) else { continue };
            // (一度だけ起こされたなら、Linux は起こした旗をそのまま答える。後で読まれて何も残っていなくても)
            let events = match woken.and_then(|heard| heard.key) {
                Some(key) => {
                    let [low, high, ..] = key.to_le_bytes();
                    u16::from_le_bytes([low, high]) & (poll.events | ALWAYS_TOLD)
                }
                None => sense(rings, (&mut *space, &mut *disk, &mut *input), poll.description, asked(poll))?.ok_or(state("調べていない要求"))?.happened,
            };
            happened.push(((*number, poll.description, poll.events, poll.repeating), Woke { events, stirred: woken.is_some() }));
        }
    }
    Ok(happened)
}

/// 起きた要求の答えを置き、終えた要求の見張りと開いたものを放す。何かが起きれば `true`。
fn answer<R: Region, S: Store>(rings: &mut Rings, (space, disk): (&mut Space<'_, R>, &mut Disk<S>), happened: &[Seeing]) -> Result<bool, End> {
    let mut moved = false;
    let mut woken = Vec::new();
    for (number, instance) in rings.instances_mut() {
        let room = instance.ring.room(&mut Window { space: &mut *space, number })?;
        let fired = instance.polls.fire(room, |poll| Ok::<_, End>(happened.iter().find(|(key, _)| *key == (number, poll.description, poll.events, poll.repeating)).map(|(_, woke)| *woke)))?;
        moved |= !fired.is_empty();
        let answers: Vec<Completion> = fired.iter().filter_map(|fired| fired.answer).collect();
        instance.publish(&mut Window { space: &mut *space, number }, &answers, &[])?;
        instance.flush_posts(&mut Window { space: &mut *space, number })?;
        woken.extend(instance.timers.take_woken());
        // (起こされた要求は、答えを置くものも行い直すものも、出したスレッドの task_work になる)
        woken.extend(fired.iter().map(|fired| fired.poll.thread));
        for Fired { poll, ended, .. } in fired {
            if !ended {
                continue;
            }
            unwatch(disk, number, &poll);
            if poll.held {
                disk.files.unhold(poll.description).map_err(crate::run::broken)?;
            }
        }
    }
    rings.note(woken);
    Ok(moved)
}

/// `poll` は標準入力を待つ。
fn on_input<S: Store>(disk: &Disk<S>, poll: &Poll) -> bool {
    matches!(disk.files.holding(poll.description), Ok(Holding::Outside(outside)) if Disk::<S>::port_of(outside) == Port::Input)
}
