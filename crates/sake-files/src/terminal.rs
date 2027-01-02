//! 疑似端末: `/dev/ptmx` を開いて作り、`/dev/pts/N` で従属側を開く。端末の振る舞いは [`Pseudo`] が持ち、ここは
//! 名前と記述子につなぐ。端末の読み書きと制御は、OS の層が [`Files::terminal`] で行う。

use crate::notice::Entry;
use sake_tty_core::{End, Opener, Pseudo, Readiness, Refused};

use sake_net_core::local::Ready;

use crate::interest::Side;
use crate::store::Store;
use crate::table::{Table, Target};
use crate::program::Program;
use crate::tree::{NewBody, NodeId};
use crate::{Answer, Failure, Files, Identity, Refusal};
use crate::shown::Device;

/// 従属側の名前の権限。
const SLAVE_RIGHTS: u16 = 0o600;
/// `/dev/pts` の権限。
const DIRECTORY_RIGHTS: u16 = 0o755;
/// `/dev/ptmx` の権限。
const EVERYONE: u16 = 0o666;
/// `/dev/pts/ptmx` の権限。
const NO_ONE: u16 = 0;
/// 端末の数の上限 (`/proc/sys/kernel/pty/max`)。
const MOST: u32 = 4096;

/// 表の持つ端末一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Terminal {
    pseudo: Pseudo,
    /// 起こしに使う番号。
    object: u64,
    /// 従属側の名前。元側を閉じると外す。
    name: Option<Program>,
}

impl Table {
    /// 使っていない、最も小さい端末の番号。
    fn free_terminal(&self) -> Answer<u32> {
        (0..MOST).find(|number| !self.terminals.contains_key(number)).ok_or(Failure::Refused(Refusal::NoSpace))
    }

    fn terminal(&self, number: u32) -> Answer<&Terminal> {
        self.terminals.get(&number).ok_or(Failure::Broken("端末が無い"))
    }

    fn terminal_mut(&mut self, number: u32) -> Answer<&mut Terminal> {
        self.terminals.get_mut(&number).ok_or(Failure::Broken("端末が無い"))
    }

    /// 端末 `number` の `end` の開いたものが一つ無くなった。
    pub(crate) fn hang_up(&mut self, number: u32, end: End) {
        let Some(terminal) = self.terminals.get_mut(&number) else { return };
        let (object, gone) = (terminal.object, terminal.pseudo.close(end));
        if end == End::Master {
            self.unplugged.extend(terminal.name.take());
            // (切れた端末は、セッションの長に SIGHUP と SIGCONT を送り、誰のものでもなくなる)
            if let Some(controlling) = terminal.pseudo.set_controlling(None) {
                self.raised.extend([Raise::Hangup, Raise::Continue].map(|signal| Raised { aim: Aim::Process(controlling.session), signal }));
            }
        }
        if gone {
            self.terminals.remove(&number);
        }
        self.wake(object, Side::Both, u32::MAX);
    }

    /// 端末 `number` の、起こしに使う番号。
    pub(crate) fn terminal_object(&self, number: u32) -> Answer<u64> {
        Ok(self.terminal(number)?.object)
    }

    /// 端末の `end` の、待たずにできること。
    pub(crate) fn terminal_ready(&self, number: u32, end: End) -> Answer<Ready> {
        let Readiness { readable, writable, hung_up, error, urgent } = self.terminal(number)?.pseudo.ready(end);
        Ok(Ready { read: readable, write: writable, ended: hung_up, unread: error, banded: false, shut: false, urgent })
    }
}

impl<S: Store> Files<S> {
    /// `/dev/ptmx` と、従属側の名前を置く `/dev/pts` を置く。`/dev/pts/ptmx` は誰も開けない (devpts の初めの設定)。
    pub(crate) fn show_terminals(&mut self, system: Identity) -> Answer<()> {
        self.tree.plant(&self.rules, b"/dev/pts", NewBody::Directory, system, system, DIRECTORY_RIGHTS)?;
        for (path, device, mode) in [(&b"/dev/ptmx"[..], Device::Ptmx, EVERYONE), (b"/dev/pts/ptmx", Device::Ptmx, NO_ONE), (b"/dev/tty", Device::Tty, EVERYONE)] {
            self.tree.plant(&self.rules, path, NewBody::Device(device), system, system, mode)?;
        }
        Ok(())
    }

    /// `/dev/ptmx` (節 `node`) を開く: 新しい端末を作り、従属側の名前を置く。開く先を返す。
    pub(crate) fn new_terminal(&mut self, node: NodeId) -> Answer<Target> {
        let number = self.table.free_terminal()?;
        let system = self.tree.node(node)?.owner;
        let path = [b"/dev/pts/".as_slice(), number.to_string().as_bytes()].concat();
        let name = self.tree.plant(&self.rules, &path, NewBody::Device(Device::Terminal(number)), system, self.own.identity, SLAVE_RIGHTS)?;
        self.tree.tell_entry(name.parent.node, &name.name, false, Entry::Created);
        let object = self.table.fresh()?;
        self.table.terminals.insert(number, Terminal { pseudo: Pseudo::default(), object, name: Some(name) });
        Ok(Target::Terminal { node, number, end: End::Master })
    }

    /// 端末 `number` の従属側 (節 `node`) を開く。錠がかかっているか、元側が閉じていれば `Refusal::Io`、`TIOCEXCL` の後で特権が無ければ `Refusal::Busy`。
    pub(crate) fn join_terminal(&mut self, node: NodeId, number: u32) -> Answer<Target> {
        let opener = if self.own.identity.user == 0 { Opener::Privileged } else { Opener::Ordinary };
        let terminal = self.table.terminal_mut(number)?;
        terminal.pseudo.open_slave(opener).map_err(|refused| match refused {
            Refused::Closed => Refusal::Io,
            Refused::Exclusive => Refusal::Busy,
        })?;
        let object = terminal.object;
        self.table.wake(object, Side::Both, u32::MAX);
        Ok(Target::Terminal { node, number, end: End::Slave })
    }

    /// 元側が閉じた端末の、従属側の名前を外す。
    pub(crate) fn discard_unplugged(&mut self) -> Answer<()> {
        for name in std::mem::take(&mut self.table.unplugged) {
            if self.tree.directory(name.parent.node)?.entry(&name.name) == Some(name.node.node) {
                self.remove_entry(name.parent.node, &name.name)?;
            }
        }
        Ok(())
    }

    /// 記述子 `fd` が端末なら、その番号と側。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 端末でなければ `None` @test(sake-files terminal::tests::the_master_makes_the_slave_name)
    pub fn terminal_of(&self, fd: i32) -> Answer<Option<(u32, End)>> {
        Ok(match self.table.description(fd)?.target {
            Target::Terminal { number, end, .. } => Some((number, end)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => None,
        })
    }

    /// 記述子 `fd` が端末なら、`act` で読み書きか制御をして、見張る者を起こす。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 端末でなければ何もせず `None` @test(sake-files terminal::tests::the_master_makes_the_slave_name)
    pub fn terminal<T, F: FnOnce(End, &mut Pseudo) -> T>(&mut self, fd: i32, act: F) -> Answer<Option<T>> {
        let Some((number, end)) = self.terminal_of(fd)? else { return Ok(None) };
        let terminal = self.table.terminal_mut(number)?;
        let before = (terminal.pseudo.ready(End::Master), terminal.pseudo.ready(End::Slave));
        let window = terminal.pseudo.window();
        let done = act(end, &mut terminal.pseudo);
        let resized = window != terminal.pseudo.window();
        let (object, after) = (terminal.object, (terminal.pseudo.ready(End::Master), terminal.pseudo.ready(End::Slave)));
        if before != after {
            self.table.wake(object, Side::Both, u32::MAX);
        }
        if resized {
            self.raise_foreground(number, Raise::Window);
        }
        Ok(Some(done))
    }
}

mod job;
#[cfg(test)]
mod tests;

pub use job::{Aim, Claim, Claimant, Ending, Handover, Raise, Raised, Waking};
