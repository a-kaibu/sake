//! 使えるのを待つ要求と、取り消し。待っているものは、開いたものの様子が変わりうる所 (システムコールの後、時間の後) で調べる。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Heard, Holding, Ready, RingWatched};
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Completion, Criteria, Fired, Instants, Poll, Repeating, Repoll, Woke};
use sake_process::space::Space;

use super::chain::Tag;
use super::perform::{Performed, negative};
use super::state::{Instance, Rings, Window};
use crate::calls::poll::seen::Seen;
use crate::calls::{Failure, Service};
use crate::disk::{Disk, Port};
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::input::{Input, Span};

/// `IORING_OP_POLL_ADD`。
const POLL_ADD: u8 = 6;
/// `IORING_OP_TIMEOUT`。
const TIMEOUT: u8 = 11;

/// 開いたものに起きていること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sensed {
    /// `events` のうち起きたことと、いつも知らせること。
    pub(super) happened: u16,
    /// 待てるものか。
    waitable: bool,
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
        Holding::Ring(number) => {
            let instance = rings.get(number).ok_or(state("待たれている輪が無い"))?;
            let mut window = Window { space, number };
            let ready = Ready { read: instance.ring.ready(&mut window)? > 0, write: instance.ring.waiting(&mut window)? < instance.ring.layout().requests(), ended: false, unread: false, banded: false, shut: false, urgent: false };
            seen(Seen::File(ready), nothing, true)
        }
        Holding::Epoll => None,
    })
}

/// `POLLRDHUP`。Linux は、頼まなくても起こす。
const HANGUP_READ: u16 = 0x2000;
/// `POLLERR`・`POLLHUP`・`POLLRDHUP`。頼まなくても答える。
const ALWAYS_TOLD: u16 = 0x2018;

/// `IORING_OP_POLL_ADD` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Awaiting {
    /// 記述子。
    pub(super) descriptor: i32,
    /// 待つこと (`POLL*`)。
    pub(super) events: u16,
    /// 起こされるたびに答える。
    pub(super) repeating: bool,
}

/// 輪 `number` が、`poll` の起こされたことを知り始める。次に調べるときに、受け付けたときの様子も調べる。
fn watch<S: Store>(disk: &mut Disk<S>, instance: &mut Instance, number: u64, poll: &Poll) -> Result<(), End> {
    if let Some(Repeating { serial, .. }) = poll.repeating {
        let events = u32::from(poll.events | HANGUP_READ);
        disk.files.ring_watch(number, RingWatched { description: poll.description, serial }, events, false).map_err(crate::run::broken)?;
        instance.unchecked.insert(serial);
    }
    Ok(())
}

/// `poll` の答える旗。`IORING_OP_POLL_ADD` は、相手が書くのをやめたことも頼まなくても知らせる。
const fn asked(poll: &Poll) -> u16 {
    match poll.then {
        None => poll.events | HANGUP_READ,
        Some(_) => poll.events,
    }
}

/// [`watch`] を解く。
fn unwatch<S: Store>(disk: &mut Disk<S>, number: u64, poll: &Poll) {
    if let Some(Repeating { serial, .. }) = poll.repeating {
        disk.files.ring_unwatch(number, RingWatched { description: poll.description, serial });
    }
}

/// 全ての輪の、時刻の来た時間切れと、使えるようになった要求の答えを置く。
///
/// # 契約
/// - 拒む: kome かホストの失敗なら `End`
/// - 後: 終わったものは待たない。終わったものがあれば `true` @test(uring::rings_time_out_like_linux) @test(uring::rings_poll_like_linux)
pub(crate) fn settle<R: Region, S: Store, I: Input>(rings: &mut Rings, (space, disk, input): (&mut Space<'_, R>, &mut Disk<S>, &mut I), now: Instants) -> Result<bool, End> {
    let mut progressed = false;
    for (number, instance) in rings.instances_mut() {
        let before = instance.timers.ended();
        instance.expire(&mut Window { space: &mut *space, number }, now)?;
        instance.flush_posts(&mut Window { space: &mut *space, number })?;
        progressed |= instance.timers.ended() != before;
    }
    if rings.instances().any(|(_, instance)| instance.polls.newest_first().any(|poll| poll.repeating.is_some() && on_input(disk, poll))) {
        crate::calls::epoll::hear(disk, input)?;
    }
    // (放した開いたものが閉じれば、ほかの待ちが起きうるので、何も起きなくなるまで繰り返す)
    loop {
        for (number, instance) in rings.instances_mut() {
            if instance.ring.placed() != instance.stirred {
                instance.stirred = instance.ring.placed();
                disk.files.ring_posted(number);
            }
        }
        let mut seen = Vec::new();
        for (number, instance) in rings.instances_mut() {
            seen.push((number, disk.files.ring_woken(number), std::mem::take(&mut instance.unchecked)));
        }
        let mut happened = Vec::new();
        for (number, heard, unchecked) in &seen {
            let Some(instance) = rings.get(*number) else { continue };
            for poll in instance.polls.newest_first() {
                let woken = match poll.repeating {
                    None if poll.then.is_none() || poll.orphaned => None,
                    None => continue,
                    Some(Repeating { serial, .. }) => match heard.iter().find(|heard| heard.serial == serial) {
                        Some(&heard) => Some(heard),
                        None if unchecked.contains(&serial) => None,
                        None => continue,
                    },
                };
                // (一度だけ起こされたなら、Linux は起こした旗をそのまま答える。後で読まれて何も残っていなくても)
                let events = match woken {
                    Some(Heard { key: Some(key), .. }) => {
                        let [low, high, ..] = key.to_le_bytes();
                        u16::from_le_bytes([low, high]) & (poll.events | ALWAYS_TOLD)
                    }
                    Some(Heard { key: None, .. }) | None => sense(rings, (&mut *space, &mut *disk, &mut *input), poll.description, asked(poll))?.ok_or(state("調べていない要求"))?.happened,
                };
                happened.push(((*number, poll.description, poll.events, poll.repeating), Woke { events, stirred: woken.is_some() }));
            }
        }
        let mut moved = false;
        for (number, instance) in rings.instances_mut() {
            let room = instance.ring.room(&mut Window { space: &mut *space, number })?;
            let fired = instance.polls.fire(room, |poll| Ok::<_, End>(happened.iter().find(|(key, _)| *key == (number, poll.description, poll.events, poll.repeating)).map(|(_, woke)| *woke)))?;
            moved |= !fired.is_empty();
            let answers: Vec<Completion> = fired.iter().filter_map(|fired| fired.answer).collect();
            instance.publish(&mut Window { space: &mut *space, number }, &answers, &[])?;
            instance.flush_posts(&mut Window { space: &mut *space, number })?;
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
        progressed |= moved;
        if !moved {
            return Ok(progressed);
        }
    }
}

/// `poll` は標準入力を待つ。
fn on_input<S: Store>(disk: &Disk<S>, poll: &Poll) -> bool {
    matches!(disk.files.holding(poll.description), Ok(Holding::Outside(outside)) if Disk::<S>::port_of(outside) == Port::Input)
}

impl Rings {
    /// 待っている時間切れか要求があるか。
    pub(crate) fn waiting(&self) -> bool {
        self.instances().any(|(_, instance)| !instance.timers.is_empty() || !instance.polls.is_empty() || !instance.ready.is_empty())
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// [`settle`] を今の様子で行う。
    pub(super) fn ring_settle(&mut self, now: Instants) -> Result<(), End> {
        settle(self.rings, (&mut self.memory.space, self.disk, self.input), now).map(drop)
    }

    /// 輪 `number` の待っている要求が、標準入力を待つか。
    pub(super) fn ring_hears_input(&self, number: u64) -> Result<bool, End> {
        let Some(instance) = self.rings.get(number) else { return Ok(false) };
        for poll in instance.polls.newest_first() {
            if let Holding::Outside(outside) = self.disk.files.holding(poll.description).map_err(crate::run::broken)?
                && Disk::<S>::port_of(outside) == Port::Input
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `IORING_OP_POLL_ADD`。起きていればすぐに答え、そうでなければ待たせる。何度も答える要求は、待てるものなら
    /// 起きていても待たせて、調べるときに答える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、待てないもので何も起きていなければ EINVAL。epoll は扱わない使い方
    /// - 後: 起きた旗の答えか、記述子を閉じても開いたものを持って待つ @test(uring::rings_poll_like_linux) @test(uring::rings_answer_repeatedly_like_linux)
    pub(super) fn ring_poll(&mut self, number: u64, Awaiting { descriptor, events, repeating }: Awaiting, tag: Tag) -> Result<Performed, Failure> {
        let Ok(description) = self.disk.files.description_number(descriptor) else { return Ok(Performed::answered(negative(Errno::BadDescriptor))) };
        // (自分の輪を持てば、輪が片付かない)
        let held = self.disk.files.ring_of(descriptor) != Ok(number);
        let of_ring = self.disk.files.ring_of(descriptor).is_ok();
        self.disk.files.hold(description).map_err(crate::calls::files::failure)?;
        let sensed = sense(self.rings, (&mut self.memory.space, self.disk, self.input), description, events | HANGUP_READ)?.ok_or(Failure::Unsupported(Case::RingOperation(POLL_ADD)))?;
        let waits = sensed.waitable && (repeating || sensed.happened == 0);
        if !(waits && held) {
            self.disk.files.unhold(description).map_err(crate::calls::files::failure)?;
        }
        if waits {
            let thread = self.number;
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            let repeating = repeating.then(|| {
                instance.watch_number = instance.watch_number.wrapping_add(1);
                Repeating { serial: instance.watch_number, of_ring }
            });
            let poll = Poll { user_data: tag.user_data, events, description, held, quiet: tag.quiet, chain: tag.chain, thread, orphaned: false, then: None, repeating };
            watch(self.disk, instance, number, &poll)?;
            instance.polls.arm(poll);
            return Ok(Performed::Armed);
        }
        let result = if sensed.happened == 0 { negative(Errno::Invalid) } else { sensed.happened.into() };
        Ok(Performed::answered(result))
    }

    /// `IORING_OP_POLL_REMOVE`。
    ///
    /// # 契約
    /// - 拒む: そのような要求が無ければ ENOENT
    /// - 後: 取り消したか、付け直した @test(uring::rings_poll_like_linux)
    pub(super) fn ring_poll_remove(&mut self, number: u64, target: u64, update: Option<Repoll>) -> Result<Performed, Failure> {
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let Some(mut poll) = instance.polls.take(|poll| poll.user_data == target && poll.then.is_none()) else { return Ok(Performed::answered(negative(Errno::NoEntry))) };
        unwatch(self.disk, number, &poll);
        if let Some(Repoll { events, user_data }) = update {
            if let Some(events) = events {
                poll.events = events;
            }
            if let Some(user_data) = user_data {
                poll.user_data = user_data;
            }
            watch(self.disk, instance, number, &poll)?;
            instance.polls.arm(poll);
            return Ok(Performed::answered(0));
        }
        if poll.held {
            self.disk.files.unhold(poll.description).map_err(crate::calls::files::failure)?;
        }
        Ok(Performed::Done { result: 0, flags: 0, later: vec![poll.canceled()], killed: None })
    }

    /// `IORING_OP_ASYNC_CANCEL`。使えるのを待つ要求、時間切れの順に探す。
    ///
    /// # 契約
    /// - 拒む: 記述子が開いていなければ EBADF、一つを探して無ければ ENOENT
    /// - 後: 当てはまるものを取り消した。全てなら数、一つなら 0 @test(uring::rings_poll_like_linux)
    pub(super) fn ring_cancel(&mut self, number: u64, criteria: Criteria) -> Result<Performed, Failure> {
        let table = self.rings.get(number).ok_or(state("輪が無い"))?.files.as_ref();
        let description = match criteria.descriptor {
            None => None,
            Some(index) if criteria.fixed => match table.and_then(|table| table.get(index)) {
                Some(held) => Some(held),
                None => return Ok(Performed::answered(negative(Errno::BadDescriptor))),
            },
            Some(fd) => match self.disk.files.description_number(fd) {
                Ok(description) => Some(description),
                Err(_) => return Ok(Performed::answered(negative(Errno::BadDescriptor))),
            },
        };
        let timers = description.is_none() && criteria.opcode.is_none_or(|opcode| opcode == TIMEOUT);
        let (mut later, mut released) = (Vec::new(), Vec::new());
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        loop {
            let poll = instance.polls.take(|poll| criteria.opcode.is_none_or(|opcode| poll.opcode() == opcode) && criteria.user_data.is_none_or(|wanted| poll.user_data == wanted) && description.is_none_or(|wanted| poll.description == wanted));
            let canceled = match poll {
                Some(poll) => {
                    unwatch(self.disk, number, &poll);
                    released.extend(poll.held.then_some(poll.description));
                    Some(poll.canceled())
                }
                None if timers => instance.timers.cancel(criteria.user_data),
                None => None,
            };
            let Some(canceled) = canceled else { break };
            later.push(canceled);
            if !criteria.all {
                break;
            }
        }
        for description in released {
            self.disk.files.unhold(description).map_err(crate::calls::files::failure)?;
        }
        let result = if criteria.all { i32::try_from(later.len()).map_err(|_| state("取り消した数"))? } else if later.is_empty() { negative(Errno::NoEntry) } else { 0 };
        Ok(Performed::Done { result, flags: 0, later, killed: None })
    }
}
