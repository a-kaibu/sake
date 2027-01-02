//! `posix_spawn` の一族と `waitpid`。作る子は [`Launch`] にして実行の側に渡し、帳簿は [`sake_mac_core::spawn`] が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{LastLink, Path, Program};
use sake_guestmem::region::Region;
use sake_mac_core::spawn::{Attributes, Children, Duplicate, FileActions, Object, Objects, Waited, flag};
use sake_mac_core::atfork::{Moment, Registration};
use sake_mac_core::membership::Member;
use sake_mac_core::stdio::Spawning;
use sake_mac_core::usage::Account;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Done, Service, Stop};
use crate::dynamic::LIBRARY;
use crate::calls::int;
use crate::end::Case;

/// `ECHILD`
const NO_CHILD: u8 = 10;
/// `waitpid` の待たない旗 (`WNOHANG`)。
const NO_WAIT: u64 = 1;
/// `posix_spawnp` が `PATH` の無いときに探すディレクトリ (`_PATH_DEFPATH`)。
const DEFAULT_PATH: &[u8] = b"/usr/bin:/bin";
/// `init` が確保する、属性や操作の番地の大きさ。
const OBJECT_ROOM: u64 = 16;
/// 引数と環境の並びの長さの上限。
const LIST_LIMIT: u64 = 1 << 16;
/// 確かめていない形。
const UNKNOWN: Stop = Stop::Unmeasured(Case::Spawn);

/// 実行ファイルを始める頼み: 子を作るか、今のプロセスを置き換える。
#[derive(Debug)]
pub(crate) struct Launch {
    /// 今のプロセスを置き換える (`execvp`)。
    pub(crate) replaces: bool,
    /// 子の番号を書く番地 (0 なら書かない)。
    pub(crate) pid_at: u64,
    /// 引いた実行ファイルの名前。
    pub(crate) path: Vec<u8>,
    /// 引いた実行ファイル。
    pub(crate) program: Program,
    /// 記述子の操作。
    pub(crate) actions: FileActions,
    /// 属性。
    pub(crate) attributes: Attributes,
    /// 引数。
    pub(crate) arguments: Vec<Vec<u8>>,
    /// 環境。
    pub(crate) environment: Vec<Vec<u8>>,
}

/// 一つのプロセスの、親と子の帳簿。
#[derive(Debug, Default)]
pub(crate) struct Kinship {
    /// 親の番号。始めのプロセスには無い。
    pub(crate) parent: Option<u32>,
    /// 受け取っていない子。
    pub(crate) children: Children,
    /// プロセスの組とセッション。0 は自分の番号 (始めのプロセス)。
    pub(crate) group: u32,
    pub(crate) session: u32,
    /// 他のプロセスの属する所 (`getpgid`・`getsid` の前に実行の側が置く)。
    pub(crate) members: Vec<Member>,
    /// このプロセスと受け取った子の使った量。
    pub(crate) account: Account,
    /// `posix_spawnattr_t` と `posix_spawn_file_actions_t` の中身。
    objects: Objects,
    /// 作るように頼まれた子。
    pub(crate) launching: Option<Launch>,
    /// 他のプロセスが居る (実行の側が呼び出しの前に置く)。
    pub(crate) company: bool,
}

impl Kinship {
    /// 番号 `pid` のこのプロセスの属する所。
    pub(crate) fn member(&self, pid: u32) -> Member {
        let led = |held: u32| if held == 0 { pid } else { held };
        Member { pid, group: led(self.group), session: led(self.session) }
    }

    /// `fork` した子の帳簿。属性と操作の番地はメモリと同じく写り、子は持たない。
    pub(crate) fn forked(&self) -> Kinship {
        Kinship { objects: self.objects.clone(), ..Kinship::default() }
    }
}

/// 0 で終わる語の並びの長さが上限より長ければ、確かめていない。
const fn within(count: u64) -> Result<(), Stop> {
    if count < LIST_LIMIT { Ok(()) } else { Err(UNKNOWN) }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `posix_spawn` の一族と `waitpid` を実行する。
    pub(super) fn spawning(&mut self, cpu: &Cpu, call: Spawning) -> Result<Done, Stop> {
        let [first, second, third, fourth, fifth, sixth] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg));
        let value = match call {
            Spawning::ActionsInit => self.made_object(first, Object::Actions(FileActions::default()))?,
            Spawning::AttributesInit => self.made_object(first, Object::Attributes(Attributes::default()))?,
            Spawning::ActionsDestroy | Spawning::AttributesDestroy => self.destroyed(first)?,
            Spawning::ActionsDuplicate => {
                let (from, to) = (int(second), int(third));
                // (負の番号と、同じ番号の写しの答え方は確かめていない)
                if from < 0 || to < 0 || from == to {
                    return Err(UNKNOWN);
                }
                self.actions(first)?.0.push(Duplicate { from, to });
                0
            }
            Spawning::SetFlags => {
                let [low, high, ..] = second.to_le_bytes();
                let flags = u16::from_le_bytes([low, high]);
                if flags & !(flag::SETPGROUP | flag::SETSIGDEF | flag::CLOEXEC_DEFAULT) != 0 {
                    return Err(UNKNOWN);
                }
                self.attributes(first)?.flags = flags;
                0
            }
            Spawning::SetGroup => {
                // (組を分ける先の番号は、確かめていない)
                if int(second) != 0 {
                    return Err(UNKNOWN);
                }
                self.attributes(first)?.group = 0;
                0
            }
            Spawning::SetDefaults => {
                let set = self.take(second, 4)?;
                let &[a, b, c, d] = set.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
                self.attributes(first)?.defaults = u32::from_le_bytes([a, b, c, d]);
                0
            }
            Spawning::Spawn | Spawning::SpawnPath => return self.spawn_request([first, second, third, fourth, fifth, sixth], call == Spawning::SpawnPath),
            Spawning::Wait => return self.wait_child(int(first), second, third),
            Spawning::Fork => return Ok(Done::Fork),
            Spawning::AtforkAdd => {
                self.libc.atfork.add(Registration { prepare: first, parent: second, child: third });
                0
            }
            Spawning::BeforeFork => self.fork_handler(Moment::Prepare, first),
            Spawning::AfterForkParent => self.fork_handler(Moment::Parent, first),
            Spawning::AfterForkChild => self.fork_handler(Moment::Child, first),
            Spawning::Execute => return self.execute_request(first, second),
        };
        Ok(Done::Value(value))
    }

    /// `init`: 中身の番地を確保して、`out` に書く。
    fn made_object(&mut self, out: u64, object: Object) -> Result<u64, Stop> {
        let at = self.allocate(OBJECT_ROOM)?;
        self.store(out, &at.to_le_bytes())?;
        self.libc.kin.objects.put(at, object);
        Ok(0)
    }

    /// `destroy`: `holder` の指す中身を捨てる。
    fn destroyed(&mut self, holder: u64) -> Result<u64, Stop> {
        let at = self.word(holder)?;
        if !self.libc.kin.objects.remove(at) || !self.libc.heap.release(at) {
            return Err(UNKNOWN);
        }
        Ok(0)
    }

    /// `holder` の指す中身。
    fn spawn_object(&mut self, holder: u64) -> Result<&mut Object, Stop> {
        let at = self.word(holder)?;
        self.libc.kin.objects.get_mut(at).ok_or(UNKNOWN)
    }

    /// `holder` の指す記述子の操作。
    fn actions(&mut self, holder: u64) -> Result<&mut FileActions, Stop> {
        match self.spawn_object(holder)? {
            Object::Actions(actions) => Ok(actions),
            Object::Attributes(_) => Err(UNKNOWN),
        }
    }

    /// `holder` の指す属性。
    fn attributes(&mut self, holder: u64) -> Result<&mut Attributes, Stop> {
        match self.spawn_object(holder)? {
            Object::Attributes(attributes) => Ok(attributes),
            Object::Actions(_) => Err(UNKNOWN),
        }
    }

    /// 0 で終わる番地の並び `at` の文字列。
    fn list(&mut self, at: u64) -> Result<Vec<Vec<u8>>, Stop> {
        let mut texts = Vec::new();
        if at == 0 {
            return Ok(texts);
        }
        let mut entry = at;
        loop {
            let text = self.word(entry)?;
            if text == 0 {
                return Ok(texts);
            }
            texts.push(self.whole(text)?);
            within(len64(texts.len()))?;
            entry = entry.wrapping_add(8);
        }
    }

    /// `name` の実行ファイルを引く。`/` の無い名前は、`search` なら `PATH` のディレクトリを順に見る。
    fn program(&mut self, name: &[u8], search: bool) -> Result<(Vec<u8>, Program), Stop> {
        if !search || name.contains(&b'/') {
            let program = self.files.executable(Path::here(name), LastLink::Follow)?;
            return Ok((name.to_vec(), program));
        }
        let at = self.environment(b"PATH")?;
        let directories = if at == 0 { DEFAULT_PATH.to_vec() } else { self.whole(at)? };
        let mut refused = None;
        for directory in directories.split(|byte| *byte == b':') {
            let directory = if directory.is_empty() { b".".as_slice() } else { directory };
            let path = [directory, b"/", name].concat();
            match self.files.executable(Path::here(&path), LastLink::Follow) {
                Ok(program) => return Ok((path, program)),
                // (無い所は次を見て、許されない所は覚えて続ける)
                Err(sake_files::Failure::Refused(refusal @ sake_files::Refusal::Denied)) => refused = Some(refusal),
                Err(sake_files::Failure::Refused(sake_files::Refusal::NoEntry | sake_files::Refusal::NotDirectory)) => {}
                Err(other) => return Err(other.into()),
            }
        }
        Err(Stop::from(refused.absent(Absent::NotFound, sake_files::Refusal::NoEntry)))
    }

    /// `posix_spawn(pid, path, actions, attributes, argv, envp)`。引けなければ errno を返し、`pid` は変えない。
    fn spawn_request(&mut self, [pid_at, path, actions, attributes, arguments, environment]: [u64; 6], search: bool) -> Result<Done, Stop> {
        let name = self.whole(path)?;
        let (path, program) = match self.program(&name, search) {
            Ok(found) => found,
            Err(Stop::Errno(error)) => return Ok(Done::Value(u64::from(error))),
            Err(other) => return Err(other),
        };
        let actions = if actions == 0 { FileActions::default() } else { self.actions(actions)?.clone() };
        let attributes = if attributes == 0 { Attributes::default() } else { *self.attributes(attributes)? };
        let arguments = self.list(arguments)?;
        let environment = self.list(environment)?;
        self.libc.kin.launching = Some(Launch { replaces: false, pid_at, path, program, actions, attributes, arguments, environment });
        Ok(Done::Launch)
    }

    /// `execvp(file, argv)`。引けなければ errno を残して -1。
    fn execute_request(&mut self, file: u64, arguments: u64) -> Result<Done, Stop> {
        let name = self.whole(file)?;
        let (path, program) = match self.program(&name, true) {
            Ok(found) => found,
            Err(Stop::Errno(error)) => {
                self.set_errno(error)?;
                return Ok(Done::Value(u64::MAX));
            }
            Err(other) => return Err(other),
        };
        let arguments = self.list(arguments)?;
        let slot = LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE.saturating_add(sake_mac_core::libsystem::ENVIRONMENT)));
        let environment = self.word(slot)?;
        let environment = self.list(environment)?;
        self.libc.kin.launching = Some(Launch { replaces: true, pid_at: 0, path, program, actions: FileActions::default(), attributes: Attributes::default(), arguments, environment });
        Ok(Done::Launch)
    }

    /// `waitpid(pid, status, options)`。
    fn wait_child(&mut self, pid: i32, status_at: u64, options: u64) -> Result<Done, Stop> {
        // (プロセスの組を指す番号と、他の旗は確かめていない)
        if pid == 0 || pid < -1 || options & !NO_WAIT != 0 {
            return Err(UNKNOWN);
        }
        let asked = u32::try_from(pid).ok();
        match self.libc.kin.children.reap(asked) {
            Waited::Reaped { child, status, usage } => {
                let account = &mut self.libc.kin.account;
                account.children = account.children.joined(usage);
                if status_at != 0 {
                    self.store(status_at, &status.word().to_le_bytes())?;
                }
                Ok(Done::Value(u64::from(child)))
            }
            Waited::Running if options & NO_WAIT != 0 => Ok(Done::Value(0)),
            Waited::Running => Ok(Done::Blocked),
            Waited::NoChild => {
                self.set_errno(NO_CHILD)?;
                Ok(Done::Value(u64::MAX))
            }
        }
    }
}
