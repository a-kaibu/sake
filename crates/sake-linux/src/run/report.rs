//! `/proc` の status と stat の行を作る。

use sake_linux_core::userns::View;
use sake_linux_core::ttyctl;
use sake_linux_core::timens::Shift;

use super::*;

/// 番号 `thread` のスレッドとシグナルの設定と生死から、`/proc/<番号>/stat` の一行を作る。
pub(super) fn report<S: Store>((disk, shift): (&Disk<S>, Shift), (own, thread): (&Thread, u32), state: &ProcessState, signals: &Signals, life: Life, threads: u64) -> Vec<u8> {
    let Member { process, parent, group, session, executed } = state.member();
    let name = own.name();
    let name = shown(&name);
    let [pending, blocked, ignored, caught] = signals.masks(&state.handlers);
    let account = state.account;
    let faults = [account.own.faults, account.children.faults];
    let ticks = [account.own.ticks(), account.children.ticks()];
    // (始めた時刻は、読む側の時刻の名前空間の起動からの時計で見せる)
    let started = shift.seen(state.started) / TICK_NANOS;
    let terminal = disk.files.terminal_of_process(sake_files::Process(process)).map(|(number, controlling)| stat::Terminal { device: ttyctl::device_number(number), foreground: controlling.foreground });
    stat::line(&Status { process: thread, name, life, parent, group, session, terminal, executed, faults, ticks, started, pending, blocked, ignored, caught, nice: own.niceness.value(), threads })
}

/// 名前の欄の、終わりの 0 より前。
pub(super) fn shown(name: &[u8]) -> &[u8] {
    let mut length = 0_usize;
    for byte in name {
        if *byte == 0 {
            break;
        }
        length = length.saturating_add(1);
    }
    name.split_at(length).0
}

/// `status` を読むプロセスから見た、内容を作る相手。
#[derive(Clone, Copy)]
pub(super) struct Seen {
    /// 読む側の番号の対応。
    view: View,
    /// 相手が名前空間の権限を持つか。
    capable: bool,
    /// 相手が始めのものでない名前空間に居るか。
    named: bool,
}

impl Seen {
    /// プロセス `reader` が読む、プロセス `target` のもの。
    pub(super) fn of<S: Store>(disk: &Disk<S>, reader: u32, target: u32) -> Seen {
        Seen { view: disk.users.view(reader), capable: disk.users.capable(target), named: disk.users.number(target).is_some() }
    }
}

/// `status` の内容を作る。
pub(super) fn describe((own, number): (&Thread, u32), state: &ProcessState, signals: &Signals, life: status::Life, (queued, threads): (u64, u64), seen: Seen) -> Vec<u8> {
    let Member { process, parent, group, session, .. } = state.member();
    let identity = state.identity(own);
    let name = own.name();
    let name = shown(&name);
    let [thread, blocked, ignored, caught] = signals.masks(&state.handlers);
    let used = state.account.own;
    status::status(&Report {
        name,
        life,
        process,
        thread: number,
        parent,
        tracer: match own.trace {
            Some(tracee) => tracee.tracer(),
            None => 0,
        },
        group,
        session,
        user: seen.view.users.seen(identity.user),
        user_group: seen.view.groups.seen(identity.group),
        capable: seen.capable,
        named: seen.named,
        queued,
        no_new_privileges: own.no_new_privileges,
        huge_pages: state.huge_pages,
        seccomp: (own.confinement.mode(), own.confinement.filters()),
        queue_limit: calls::SIGNAL_QUEUE,
        signals: [thread, state.handlers.queued(), blocked, ignored, caught],
        switches: [used.voluntary, used.involuntary],
        threads,
    })
}

/// `status` に出す進み具合。
pub(super) const fn told_activity(activity: Activity) -> status::Activity {
    match activity {
        Activity::Running => status::Activity::Running,
        Activity::Sleeping => status::Activity::Sleeping,
        Activity::Uninterruptible => status::Activity::Uninterruptible,
        Activity::Stopped => status::Activity::Stopped,
        Activity::Traced => status::Activity::Traced,
    }
}
