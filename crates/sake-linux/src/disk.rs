//! プロセスから見えるファイル。意味は [`sake_files`] が持ち、ここは Linux の規則と標準の入出力を決める。

use sake_linux_core::coredump::CoreFilters;
use sake_linux_core::userns::table::Users;
use sake_linux_core::uts::Hosts;
use sake_linux_core::timens;
use sake_linux_core::owned::{Cgroups, MountOwners};
use sake_files::{HostListener, HostSocket, SocketName, Wire};
use sake_num::{Absent, OrAbsent as _};
use std::ffi::CStr;

use sake_core::host::{Stream, WallClock};
use sake_cpu::alu::low32;
use sake_linux_core::epoll::Fed;
use sake_linux_core::time::Moment;
use sake_files::store::{Borrowed, InMemory, Origin, Outside, Store};
use sake_files::{Access, Answer, Files, Process, Reading, Rules, Start, Time};

use crate::stack::Identity;

/// 標準の入出力の番号 (`Files::attach` に渡すもの)。
pub(crate) const INPUT: u32 = 0;
const OUTPUT: u32 = 1;
const ERROR: u32 = 2;
/// 始めの umask。
const MASK: u16 = 0o022;
/// 記述子の数の上限 (RLIMIT_NOFILE の既定)。
pub(crate) const DESCRIPTORS: u32 = 1024;

/// ファイルに残す、壁時計の時刻。Linux は粗い時計の時刻を残すので、同じ刻みの中の操作は同じ時刻になる。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの、粗い時計の時刻。それより前なら 0 @test(times_match_linux) @test(sake-linux disk::tests::files_keep_the_time_of_the_last_tick)
pub(crate) fn stamp(wall: WallClock) -> Time {
    let at = Moment::from(wall.since_unix_epoch()).coarse();
    Time { seconds: at.seconds.cast_signed(), nanos: low32(at.nanos) }
}

/// プロセスの外へつながる記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Port {
    /// 標準入力の読む端。
    Input,
    /// 標準出力か標準エラーの書く端。
    Output(Stream),
}

/// 初めに動かす実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Executable<'a> {
    /// 呼ばれた名前。
    pub name: &'a CStr,
    /// 内容。
    pub contents: &'a [u8],
}

pub use sake_files::{Hosted, Stamp};

/// Linux の規則で動く、標準の入出力の開いたファイルの表と木。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk<S> {
    pub(crate) files: Files<S>,
    /// 標準の入出力をつないだ時刻。
    pub(crate) started: Time,
    /// 標準入力に届いた量の覚え。
    pub(crate) fed: Fed,
    /// 利用者の名前空間。
    pub(crate) users: Users,
    /// 機械の名前の名前空間。
    pub(crate) hosts: Hosts,
    /// 時刻の名前空間。
    pub(crate) times: timens::Spaces,
    /// `coredump_filter`。
    pub(crate) cores: CoreFilters,
    /// cgroup の名前空間。
    pub(crate) cgroups: Cgroups,
    pub(crate) mounts: MountOwners,
    /// `/proc/sys/kernel/random/boot_id` の元の乱数。始めに読んだときに決まる。
    pub(crate) boot_id: Option<[u8; 16]>,
}

/// メモリの中のファイルの内容の大きさの上限 (バイト)。
const FILES_MAX: u64 = 1 << 30;

/// 始めのディレクトリの権限。木はこの実行だけのもので、使う人が持つ。
const HOME_MODE: u16 = 0o755;

/// 始めに居るディレクトリの、根からの名前。
const HOME: &[u8] = b"/home/sake";
/// 誰でも名前を作れる、一時のディレクトリ。
const TEMPORARY: &[u8] = b"/tmp";
/// 一時のディレクトリの権限 (持ち主だけが消せる印と、誰でもの読み書き)。
const TEMPORARY_MODE: u16 = 0o1777;
/// 根からの名前で呼ばれなかった実行ファイルを置く所。
const PROGRAMS: &str = "/bin/";
/// 根のディレクトリの権限。
const ROOT_MODE: u16 = 0o755;
/// 根のディレクトリと実行ファイルの持ち主。
const SYSTEM: sake_files::Identity = sake_files::Identity { user: 0, group: 0 };

/// 利用者の名前の並びの権限。
const ACCOUNTS_MODE: u16 = 0o644;

/// `/etc/hosts` の内容: 自分の機械の名前 (`uname` の `sake`) は、Debian の置き方で 127.0.1.1。
const HOSTS: &[u8] = b"127.0.0.1\tlocalhost\n127.0.1.1\tsake\n";

/// `/etc/passwd` の内容: 特権の利用者と、`identity` の利用者 (名前は [`HOME`] の `sake`)。
///
/// # 契約
/// - 後: 利用者の番号ごとに一行 @test(sake-linux disk::tests::the_users_are_named)
fn users(identity: Identity) -> String {
    let root = "root:x:0:0:root:/root:/bin/sh\n";
    if identity.user == 0 { root.to_owned() } else { format!("{root}sake:x:{}:{}:sake:/home/sake:/bin/sh\n", identity.user, identity.group) }
}

/// `/etc/group` の内容。
///
/// # 契約
/// - 後: グループの番号ごとに一行 @test(sake-linux disk::tests::the_users_are_named)
fn groups(identity: Identity) -> String {
    let root = "root:x:0:\n";
    if identity.group == 0 { root.to_owned() } else { format!("{root}sake:x:{}:\n", identity.group) }
}

/// 時刻 `wall` に作った、`identity` の持つ空のディレクトリに居て、`program` を動かすプロセスのファイル。書いたファイルはメモリの中だけにある。
///
/// # 契約
/// - 拒む: 標準の入出力を開けないか、実行ファイルを置けなければ、その理由
/// - 後: 標準の入出力だけが開いている @test(sake-linux disk::tests::a_program_starts_in_an_empty_directory)
pub fn home(identity: Identity, wall: WallClock, program: Executable<'_>) -> Answer<Disk<InMemory>> {
    Disk::new(identity, HOME_MODE, Reading::Relative, InMemory::new(FILES_MAX), wall, program)
}

/// [`home`] と同じファイルで、中身が `origin` にあるファイルを置ける ([`Disk::host_lend`])。
///
/// # 契約
/// - 拒む: [`home`] と同じ
/// - 後: [`home`] と同じ @test(a_lent_library_is_read_from_the_host)
pub fn home_outside<O: Origin>(identity: Identity, wall: WallClock, program: Executable<'_>, origin: O) -> Answer<Disk<Outside<O>>> {
    Disk::new(identity, HOME_MODE, Reading::Relative, Outside::new(FILES_MAX, origin), wall, program)
}

impl<O: Origin> Disk<Outside<O>> {
    /// ホストの中身 `far` を中身に持つファイルを、[`Disk::host_put`] のファイルと同じく置く。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_lend`] と同じ
    /// - 後: [`Files::host_lend`] と同じ @test(a_lent_library_is_read_from_the_host)
    pub fn host_lend(&mut self, path: &[u8], far: Borrowed, stamp: Stamp) -> Answer<()> {
        self.files.host_lend(path, SYSTEM, far, stamp)
    }
}

impl<S: Store> Disk<S> {
    /// ホストの相手が待ち受ける名前を置くディレクトリを、根からの名前 `path` に作る。誰でも中に名前を作れる
    /// (`/tmp/.X11-unix` と同じ権限)。
    ///
    /// # 契約
    /// - 拒む: [`Files::furnish`] と同じ
    /// - 後: `path` は権限 01777 の空のディレクトリ @test(sake-linux disk::tests::a_directory_for_sockets_is_shared)
    pub fn host_directory(&mut self, path: &[u8]) -> Answer<()> {
        self.files.furnish(path, SYSTEM, TEMPORARY_MODE)
    }

    /// ホストの渡すもの (動的リンカと共有ライブラリなど) を、根からの名前 `path` に置く。途中に無いディレクトリも作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば (ディレクトリの上のディレクトリを除く) その理由
    /// - 後: `path` は `what` のもの。ファイルとディレクトリは誰でも読めて実行できる @test(sake-linux disk::tests::the_host_puts_folders_programs_and_links)
    /// - 失敗: 変えうる self.files — 途中のディレクトリを作った後で断る
    pub fn host_put(&mut self, path: &[u8], what: Hosted<'_>) -> Answer<()> {
        self.files.host_put(path, SYSTEM, what)
    }

    /// 外との通信の口 ([`Files::wire`])。`run` を [`Options::yields`](crate::run::Options) で回す呼ぶ側が使う。
    pub const fn wire(&mut self) -> Wire<'_, S> {
        self.files.wire()
    }

    /// `name` で流れの接続を待ち受ける ([`Files::host_listen`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_listen`] と同じ
    /// - 後: ゲストの `connect` はこの名前の列に入る @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_listen(&mut self, name: SocketName<'_>) -> Answer<HostListener> {
        self.files.host_listen(name)
    }

    /// 待っている接続を一つ受け付ける ([`Files::host_accept`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_accept`] と同じ
    /// - 後: 受け付けた接続 @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_accept(&mut self, listener: &HostListener) -> Answer<Option<HostSocket>> {
        self.files.host_accept(listener)
    }

    /// 届いている内容を読む ([`Files::host_receive`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_receive`] と同じ
    /// - 後: 読んだ長さ @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_receive(&mut self, socket: &HostSocket, out: &mut [u8]) -> Answer<usize> {
        self.files.host_receive(socket, out)
    }

    /// 相手へ送る ([`Files::host_send`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_send`] と同じ
    /// - 後: 相手の列の後ろに入る @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_send(&mut self, socket: &HostSocket, data: &[u8]) -> Answer<()> {
        self.files.host_send(socket, data)
    }

    /// 接続を閉じる ([`Files::host_close`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_close`] と同じ
    /// - 後: ゲストは届いた内容の後に終わりを読む @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_close(&mut self, socket: HostSocket) -> Answer<()> {
        self.files.host_close(socket)
    }

    /// 待ち受けをやめる ([`Files::host_unlisten`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_unlisten`] と同じ
    /// - 後: 名前への `connect` は断られる @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    pub fn host_unlisten(&mut self, listener: HostListener) -> Answer<()> {
        self.files.host_unlisten(listener)
    }

    /// 時刻 `wall` に作った、`identity` の持つ、権限 `mode` の空のディレクトリに居て、標準の入出力だけが開いている、`program` を動かす
    /// プロセスのファイル。読んだ時刻は `reading` の通りに残す。
    ///
    /// # 契約
    /// - 拒む: 標準の入出力を開けないか、実行ファイルを置けなければ、その理由
    /// - 後: 記述子 0 は読む端、1 と 2 は書く端。動いているプログラムは、根からの名前なら `program` の名前に、他は `/bin` にある @test(files_match_linux)
    pub fn new(identity: Identity, mode: u16, reading: Reading, store: S, wall: WallClock, program: Executable<'_>) -> Answer<Disk<S>> {
        let now = stamp(wall);
        let own = sake_files::Identity { user: identity.user, group: identity.group };
        let mut files = Files::new(Rules { reading, ..Rules::LINUX }, Start { process: Process(identity.process), identity: own, root: SYSTEM, mode: ROOT_MODE, mask: MASK, descriptors: DESCRIPTORS.cast_signed(), now }, store);
        files.settle(HOME, SYSTEM, own, mode)?;
        files.furnish(TEMPORARY, SYSTEM, TEMPORARY_MODE)?;
        files.supply(b"/etc/passwd", SYSTEM, ACCOUNTS_MODE, users(identity).as_bytes())?;
        files.supply(b"/etc/group", SYSTEM, ACCOUNTS_MODE, groups(identity).as_bytes())?;
        files.supply(b"/etc/hosts", SYSTEM, ACCOUNTS_MODE, HOSTS)?;
        files.show_processes(SYSTEM)?;
        // (番号 1 の init と始めの親は実行の外に居る)
        if identity.process != 1 {
            files.reveal_init(SYSTEM)?;
        }
        files.overlook(Process(identity.parent));
        files.show_devices(SYSTEM)?;
        let Executable { name, contents } = program;
        let name = name.to_bytes();
        let last = name.rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, &[]);
        let path = if name.starts_with(b"/") { name } else { &[PROGRAMS.as_bytes(), last].concat() };
        files.install(path, SYSTEM, contents)?;
        files.attach(0, INPUT, Access::Read)?;
        files.attach(1, OUTPUT, Access::Write)?;
        files.attach(2, ERROR, Access::Write)?;
        Ok(Disk { files, started: now, fed: Fed::default(), users: Users::default(), hosts: Hosts::default(), times: timens::Spaces::default(), cores: CoreFilters::default(), cgroups: Cgroups::default(), mounts: MountOwners::default(), boot_id: None })
    }

    /// 名前解決の設定 (`/etc/resolv.conf`) を置く。外への口を引き受ける呼ぶ側が、その内容を持つ。
    ///
    /// # 契約
    /// - 拒む: 置けなければ、その理由
    /// - 後: ゲストが読める @test(sake-linux disk::tests::the_resolver_is_told)
    pub fn resolve_with(&mut self, contents: &[u8]) -> Answer<()> {
        self.files.supply(b"/etc/resolv.conf", SYSTEM, ACCOUNTS_MODE, contents)
    }

    /// 外の口の番号 `outside` の口。
    pub(crate) const fn port_of(outside: u32) -> Port {
        match outside {
            INPUT => Port::Input,
            OUTPUT => Port::Output(Stream::Out),
            // (`new` の付けた三つの番号の残り)
            _ => Port::Output(Stream::Err),
        }
    }

    /// 記述子 `fd` の指す、外への口。
    ///
    /// # 契約
    /// - 拒む: 開いていなければその理由
    /// - 後: 標準の入出力か、その写しなら口、他は `None` @test(files_match_linux)
    pub(crate) fn port(&self, fd: u32) -> Answer<Option<Port>> {
        Ok(self.files.beyond(fd.cast_signed())?.map(Self::port_of))
    }
}

mod users;
pub(crate) use self::users::{Entry, Who};
#[cfg(test)]
mod tests;
