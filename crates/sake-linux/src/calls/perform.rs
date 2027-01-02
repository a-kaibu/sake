//! 呼び出し一つを、担当の処理へ振り分ける。

use sake_linux_core::pidns::Named;
use sake_linux_core::sched_attr::Reading;

use super::*;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// システムコール `call` を行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他は成功の答え @test(sort_orders_like_linux)
    pub(super) fn perform(&mut self, call: Call, request: &Request) -> Result<Outcome, Failure> {
        // 番地・長さ・位置は 64 ビットのまま、C の int・unsigned int の引数は下の 32 ビットだけを見る。
        let [first, second, third, fourth, fifth, sixth] = request.arguments;
        let [first32, second32, third32, fourth32, fifth32, sixth32] = request.arguments.map(low32);
        // (内容を減らしうる呼び出しの前に、置いてある量を最大に数える)
        if matches!(call, Call::Break | Call::Map | Call::MapBytes | Call::Unmap | Call::Execute | Call::ExecuteAt) {
            self.observe()?;
        }
        if let Some(access) = self.remote_access(call, request.arguments)? {
            return Ok(Outcome::Remote(access));
        }
        if let Some(owner) = self.owning(call, request.arguments)? {
            return Ok(Outcome::Jobs(owner));
        }
        if let Some(read) = self.positioned_told(call, request.arguments)? {
            return Ok(Outcome::Told(read));
        }
        match call {
            Call::Exit => {
                let [code, ..] = first32.to_le_bytes();
                return Ok(Outcome::Left(code));
            }
            Call::ExitGroup => {
                let [code, ..] = first32.to_le_bytes();
                return Ok(Outcome::Exit(code));
            }
            Call::System => return Ok(Outcome::System(first)),
            Call::Control => return self.device_control(first32, second32, third),
            Call::Message(call) => self.messages(call, request.arguments),
            Call::Unbuilt => Err(Errno::NoCall.into()),
            Call::Semaphore(call) => self.semaphores(call, request.arguments),
            Call::Segment(call) => self.segments(call, request.arguments),
            Call::Notify(call) => self.inotify(call, request.arguments),
            Call::Ring(call) => self.ring(call, request.arguments),
            Call::Priority => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::Priority { which: first32, who: second32 }))),
            Call::SetPriority => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::SetPriority { which: first32, who: second32, value: third32.cast_signed() }))),
            Call::IoPriority => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::IoPriority { which: first32, who: second32 }))),
            Call::SetIoPriority => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::SetIoPriority { which: first32, who: second32, value: third32 }))),
            Call::Affinity => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::Affinity { process: first32, length: second32, at: third }))),
            Call::SetAffinity => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::SetAffinity { process: first32, length: second32, at: third }))),
            Call::SchedulingAttributes => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::Attributes(Reading { process: first32, at: second, length: third32, flags: fourth32 })))),
            Call::SetSchedulingAttributes => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::SetAttributes { process: first32, at: second, flags: third32 }))),
            Call::Scheduling(query) => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::Policy { query, first: first32, second, third }))),
            Call::Yield => return Ok(Outcome::Schedule(self.aimed(SchedulerCall::Yield))),
            Call::Fork => return Ok(Outcome::Spawn(Spawn::forking(Sharing::Copy))),
            Call::VirtualFork => return Ok(Outcome::Spawn(Spawn::forking(Sharing::Borrow))),
            Call::Clone => {
                // (x86-64 の引数は子の番号の番地が先で、他は局所の場所が先)
                let [child, local] = match self.abi {
                    Abi::X64 => [fourth, fifth],
                    Abi::I386 | Abi::Arm64 => [fifth, fourth],
                };
                let cloning = clone::combined(first32).map_err(unmade)?;
                self.may_enter(cloning.entering)?;
                return Ok(Outcome::Spawn(spawned(cloning, second, third, child, local)));
            }
            Call::CloneWith => return self.clone_with(first, second).map(Outcome::Spawn),
            Call::WaitPid => return await_child(self.pids(), first32, second, third32, 0).map(Outcome::Await),
            Call::Wait => return await_child(self.pids(), first32, second, third32, fourth).map(Outcome::Await),
            Call::WaitId => {
                let (held, nonblocking) = self.waited_descriptor(first32, second32);
                let wanted = waiting::wanting(waiting::Asked { kind: first32, id: second32, options: fourth32 }, held, self.pids());
                return Ok(match wanted {
                    Ok(Wanting { child, at_once, exited, stops, continues, kept, cloned_only }) => {
                        let information = Some(Information { at: third, exited, kept });
                        Outcome::Await(Await { child, status_at: 0, usage_at: fifth, at_once: at_once || nonblocking, would_block: nonblocking && !at_once, stops, continues, cloned_only, information })
                    }
                    Err(errno) => Outcome::Refusing { errno, at: third },
                });
            }
            Call::Read => {
                if let Some(read) = self.told_read(first32, second, third) {
                    return Ok(Outcome::Told(read));
                }
                self.read(first32, &[(second, third)])
            }
            Call::ReadVector => self.read_vector(first32, second, third),
            Call::Write => self.write(first32, &[(second, third)]),
            Call::WriteVector => self.write_vector(first32, second, third),
            Call::Break => self.memory.set_break(first).map_err(Failure::End),
            Call::Map => self.map_memory(FileMap { at: first, len: second, bits: third32, flags: fourth32, descriptor: fifth32, offset: sixth.saturating_mul(u64::from(sake_mem::guest::PAGE)) }),
            Call::MapBytes => {
                if page_down(sixth) == sixth { self.map_memory(FileMap { at: first, len: second, bits: third32, flags: fourth32, descriptor: fifth32, offset: sixth }) } else { Err(Errno::Invalid.into()) }
            }
            Call::Unmap => self.memory.unmap(first, second),
            Call::Protect => self.memory.protect(first, second, third),
            Call::LockMemory => self.lock_memory(first, second, 0),
            Call::LockMemoryWith => self.lock_memory(first, second, third32),
            Call::UnlockMemory => self.unlock_memory(first, second),
            Call::UnlockAllMemory => {
                self.memory.unlock_all_memory();
                Ok(0)
            }
            Call::MemoryAdvise => self.memory.advise_memory(first, second, third32),
            Call::MemorySync => self.memory.sync_memory(first, second, third32),
            Call::Remap => self.memory.remap(Asked { old: Stretch { at: first, length: second }, length: third, flags: fourth, to: fifth }),
            Call::Name => self.name(first),
            Call::Personality => self.personality(first32),
            // (64 ビットでは、長さは三つ目の引数そのもの)
            Call::Advise if self.abi.word() == 8 => self.advise(first32.cast_signed(), third.cast_signed(), fourth32),
            Call::Advise => self.advise(first32.cast_signed(), fourth.cast_signed(), fifth32),
            Call::AdviseWide => self.advise(first32.cast_signed(), self.abi.position([fourth, fifth]), sixth32),
            Call::CopyRange => self.copy_range([first, second, third, fourth], fifth, sixth32),
            Call::SetAttribute => self.attributes(Extended::Set, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::SetLinkAttribute => self.attributes(Extended::Set, Subject::Link(first), [second, third, fourth, fifth]),
            Call::SetOpenAttribute => self.attributes(Extended::Set, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Attribute => self.attributes(Extended::Get, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::LinkAttribute => self.attributes(Extended::Get, Subject::Link(first), [second, third, fourth, fifth]),
            Call::OpenAttribute => self.attributes(Extended::Get, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Attributes => self.attributes(Extended::List, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::LinkAttributes => self.attributes(Extended::List, Subject::Link(first), [second, third, fourth, fifth]),
            Call::OpenAttributes => self.attributes(Extended::List, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::RemoveAttribute => self.attributes(Extended::Remove, Subject::Followed(first), [second, third, fourth, fifth]),
            Call::RemoveLinkAttribute => self.attributes(Extended::Remove, Subject::Link(first), [second, third, fourth, fifth]),
            Call::RemoveOpenAttribute => self.attributes(Extended::Remove, Subject::Open(first32.cast_signed()), [second, third, fourth, fifth]),
            Call::Process => Ok(self.own_number(self.identity().process)),
            Call::ThreadNumber => Ok(self.own_number(self.number)),
            // set_tid_address の答えもスレッドの番号。覚えた番地には、このメモリを手放すときに 0 を書く。
            Call::ThreadAddress => {
                self.thread.clear_at(first);
                Ok(self.own_number(self.number))
            }
            Call::Parent => Ok(self.own_number(self.identity().parent)),
            Call::User16 => Ok(narrow(self.view().users.seen(self.identity().user)).into()),
            Call::Group16 => Ok(narrow(self.view().groups.seen(self.identity().group)).into()),
            Call::User => Ok(self.view().users.seen(self.identity().user).into()),
            Call::Group => Ok(self.view().groups.seen(self.identity().group).into()),
            Call::UserTriple16 => {
                let [low, high, ..] = narrow(self.view().users.seen(self.identity().user)).to_le_bytes();
                self.triple([first, second, third], &[low, high])
            }
            Call::GroupTriple16 => {
                let [low, high, ..] = narrow(self.view().groups.seen(self.identity().group)).to_le_bytes();
                self.triple([first, second, third], &[low, high])
            }
            Call::UserTriple => self.triple([first, second, third], &self.view().users.seen(self.identity().user).to_le_bytes()),
            Call::GroupTriple => self.triple([first, second, third], &self.view().groups.seen(self.identity().group).to_le_bytes()),
            Call::RobustList => robust::head(self.abi.longs(), second).map(|()| {
                self.thread.guard(first);
                0
            }).map_err(Failure::from),
            Call::Poll => self.poll(first, second32, third32),
            Call::EpollCreate => self.epoll_create(first32.cast_signed()),
            Call::EpollOpen => self.epoll_open(first32),
            Call::EpollControl => self.epoll_control(epoll::Controlled { watch: Watch { epoll: first32.cast_signed(), fd: third32.cast_signed() }, operation: second32, event: fourth }),
            Call::EpollWait => self.epoll_wait(first32.cast_signed(), [second, 0, 0], third, fourth32),
            Call::EpollPwait => self.epoll_wait(first32.cast_signed(), [second, fifth, sixth], third, fourth32),
            Call::PollFor(shape) => self.poll_for((first, second32), (third, shape), (fourth, fifth)),
            Call::Select(form) => self.select(form, request.arguments),
            Call::SignalAction => self.signal_action(first32, second, third, fourth),
            Call::SignalMask => self.signal_mask(first32, second, third, fourth),
            Call::SignalStack => self.signal_stack(request.pointer, first, second),
            Call::SignalSuspend => self.signal_suspend(first, second),
            Call::OldSignalSuspend => Err(self.suspend_until_signal(u64::from(third32))),
            Call::Pause => Err(self.suspend_until_signal(self.signals.blocked())),
            Call::SignalPending => self.signal_pending(first, second),
            Call::Usage => self.usage(first32, second),
            Call::Times => self.times(first),
            Call::Privileged(wanted) => self.privileged(wanted, request),
            Call::Trace => return Ok(Outcome::Trace(Tracing { request: first32, thread: self.target(second32), address: third, data: fourth })),
            Call::PeerRead => return self.peers(request, false),
            Call::PeerWrite => return self.peers(request, true),
            Call::Kill => return kill(self.pids(), first32, second32),
            Call::CurrentProcessor => self.current_processor(first, second),
            Call::ProcessDescriptor => return process_descriptor(self.pids(), first32, second32),
            Call::SetNamespace => return Ok(Outcome::Join { fd: first32.cast_signed(), flags: second32 }),
            Call::SignalDescriptor => return self.signal_descriptor(first32, second32, third, fourth32),
            Call::GroupOf => return Ok(Outcome::Jobs(JobCall::Group(self.named(first32)?))),
            Call::OwnGroup => return Ok(Outcome::Jobs(JobCall::Group(0))),
            Call::JoinGroup => {
                let group = self.pids().global_or_special(Named::new(second32));
                return Ok(Outcome::Jobs(JobCall::Join { process: self.named(first32)?, group }));
            }
            Call::SessionOf => return Ok(Outcome::Jobs(JobCall::Session(self.named(first32)?))),
            Call::NewSession => return Ok(Outcome::Jobs(JobCall::Lead)),
            Call::ThreadKill => return thread_kill(self.pids(), None, first32, second32),
            Call::ThreadGroupKill => return thread_kill(self.pids(), Some(first32), second32, third32),
            Call::SetUser16 => self.set_user_id(widen(first32)),
            Call::SetGroup16 => self.set_group_id(widen(first32)),
            Call::SetUser => self.set_user_id(first32),
            Call::FileOwner16(side) => self.set_file_owner(side, widen(first32)).map(|old| narrow(old).into()),
            Call::FileOwner(side) => self.set_file_owner(side, first32).map(u64::from),
            Call::SetGroup => self.set_group_id(first32),
            Call::Random => self.random(first, second, third32),
            Call::OldLimit => self.limit(first32, second, i32::MAX.cast_unsigned().into()),
            Call::Limit => self.limit(first32, second, self.abi.width().last().get()),
            Call::Limits => self.limits(first32, second32, third, fourth),
            Call::SetLimit => self.set_limit(first32, second),
            Call::ProcessControl => return self.process_control(first32, [second, third, fourth, fifth]),
            Call::Seccomp => return self.seccomp(first32, second32, third),
            Call::Restartable => return self.restartable(first, second32, third32, fourth32),
            Call::SendFile => self.send_file(first32, second32, third, fourth, false),
            Call::SendFile64 => self.send_file(first32, second32, third, fourth, true),
            Call::Seconds => self.seconds(first),
            Call::TimeOfDay => self.time_of_day(first, second),
            Call::AdjustTime(layout) => self.adjust_time(None, first, layout),
            Call::AdjustClock(layout) => self.adjust_time(Some(first32), second, layout),
            Call::Clock => self.clock(first32, second, Shape::Long),
            Call::Clock64 => self.clock(first32, second, Shape::Wide),
            Call::Resolution => self.clock_resolution(first32, second, Shape::Long),
            Call::Resolution64 => self.clock_resolution(first32, second, Shape::Wide),
            Call::Timers(call) => self.timers(call, [first, second, third, fourth]),
            Call::Sleep => self.sleep(1, 0, first, Shape::Long),
            Call::SleepClock => self.sleep(first32, second32, third, Shape::Long),
            Call::SleepClock64 => self.sleep(first32, second32, third, Shape::Wide),
            // (対応を書けるのは自分の番号だけで、グループの対応の前に `setgroups` を禁じるので、許される名前空間は無い)
            Call::SetGroups => if self.identity().superuser() { Err(Failure::Unsupported(Case::Administration)) } else { Err(Errno::NotPermitted.into()) },
            Call::Groups => if first32.cast_signed() < 0 { Err(Errno::Invalid.into()) } else { Ok(0) },
            Call::Sync => Ok(0),
            Call::Futex(shape) => self.futex(first, second32, third32, fourth, low32(sixth), shape),
            // (`/proc/sys/kernel/dmesg_restrict` は 1: 特権の無い利用者には、何も許さない)
            Call::Log => Err(Errno::NotPermitted.into()),
            Call::Execute => return self.execute(files::AT_CURRENT, first, second, third, 0),
            Call::ExecuteAt => return self.execute(first32, second, third, fourth, fifth32),
            Call::File(call) => self.file(call, [first, second, third, fourth, fifth, sixth]),
        }.map(Outcome::Answer)
    }
}
