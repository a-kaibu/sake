//! プロセスから見えるファイル。意味は [`sake_files`] が持ち、ここは Linux の規則と標準の入出力を決める。

use sake_files::{HostListener, HostSocket, SocketName, Wire};
use sake_num::{Absent, OrAbsent as _};
use std::ffi::CStr;

use sake_core::host::{Stream, WallClock};
use sake_cpu::alu::low32;
use sake_files::store::{InMemory, Store};
use sake_files::{Access, Answer, Files, Process, Reading, Rules, Start, Time};

use crate::stack::Identity;

/// 標準の入出力の番号 (`Files::attach` に渡すもの)。
const INPUT: u32 = 0;
const OUTPUT: u32 = 1;
const ERROR: u32 = 2;
/// 始めの umask。
const MASK: u16 = 0o022;
/// 記述子の数の上限 (RLIMIT_NOFILE の既定)。
pub(crate) const DESCRIPTORS: u32 = 1024;

/// カーネルが粗い時計を進める間 (CONFIG_HZ = 250 の一刻み) のナノ秒。
pub(crate) const TICK: u64 = 4_000_000;
/// [`WallClock`] の一つのナノ秒。
const WALL_UNIT: u64 = 100;

/// 粗い時計の指す、壁時計の時刻。
///
/// # 契約
/// - 後: `wall` 以前の、一番近い刻みの時刻 @test(sake-linux disk::tests::files_keep_the_time_of_the_last_tick)
pub(crate) const fn coarse(wall: WallClock) -> WallClock {
    WallClock { utc: wall.utc.saturating_sub(wall.utc % (TICK / WALL_UNIT)), bias: wall.bias }
}

/// ファイルに残す、壁時計の時刻。Linux は粗い時計の時刻を残すので、同じ刻みの中の操作は同じ時刻になる。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの、粗い時計の時刻。それより前なら 0 @test(times_match_linux) @test(sake-linux disk::tests::files_keep_the_time_of_the_last_tick)
pub(crate) const fn stamp(wall: WallClock) -> Time {
    let ticks = coarse(wall).utc.saturating_sub(WallClock::EPOCH_1970);
    Time { seconds: (ticks / 10_000_000).cast_signed(), nanos: low32((ticks % 10_000_000).wrapping_mul(100)) }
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

/// ホストが木に置くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hosted<'a> {
    /// ディレクトリ。
    Folder,
    /// 誰でも読めて実行できるファイルと、その内容。
    Program(&'a [u8]),
    /// シンボリックリンクと、指す名前。
    Link(&'a [u8]),
}

/// Linux の規則で動く、標準の入出力の開いたファイルの表と木。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk<S> {
    pub(crate) files: Files<S>,
    /// 標準の入出力をつないだ時刻。
    pub(crate) started: Time,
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

/// ホストの渡すプログラムの権限。
const PROGRAM_MODE: u16 = 0o755;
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
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub fn home(identity: Identity, wall: WallClock, program: Executable<'_>) -> Answer<Disk<InMemory>> {
    Disk::new(identity, HOME_MODE, Reading::Relative, InMemory::new(FILES_MAX), wall, program)
}

impl<S: Store> Disk<S> {
    /// ホストの相手が待ち受ける名前を置くディレクトリを、根からの名前 `path` に作る。誰でも中に名前を作れる
    /// (`/tmp/.X11-unix` と同じ権限)。
    ///
    /// # 契約
    /// - 拒む: [`Files::furnish`] と同じ
    /// - 後: `path` は権限 01777 の空のディレクトリ @test(sake-linux disk::tests::a_directory_for_sockets_is_shared)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 名前はどのバイト列でも
    pub fn host_directory(&mut self, path: &[u8]) -> Answer<()> {
        self.files.furnish(path, SYSTEM, TEMPORARY_MODE)
    }

    /// ホストの渡すもの (動的リンカと共有ライブラリなど) を、根からの名前 `path` に置く。途中に無いディレクトリも作る。
    ///
    /// # 契約
    /// - 拒む: もう在れば (ディレクトリの上のディレクトリを除く) その理由
    /// - 後: `path` は `what` のもの。ファイルとディレクトリは誰でも読めて実行できる @test(sake-linux disk::tests::the_host_puts_folders_programs_and_links)
    /// - 変える: self.files
    /// - 失敗: 変えうる self.files — 途中のディレクトリを作った後で断る
    ///
    /// 篩型で絞らない: 名前と内容はどのバイト列でも
    pub fn host_put(&mut self, path: &[u8], what: Hosted<'_>) -> Answer<()> {
        match what {
            Hosted::Folder => {
                let made = self.files.furnish(path, SYSTEM, PROGRAM_MODE);
                // (在るディレクトリは、そのまま使う)
                let there = self.files.stat(sake_files::Path::here(path), false).is_ok_and(|shown| shown.kind == sake_files::Kind::Directory);
                if there { Ok(()) } else { made }
            }
            Hosted::Program(contents) => self.files.supply(path, SYSTEM, PROGRAM_MODE, contents),
            Hosted::Link(to) => self.files.supply_link(path, SYSTEM, to),
        }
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
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_listen(&mut self, name: SocketName<'_>) -> Answer<HostListener> {
        self.files.host_listen(name)
    }

    /// 待っている接続を一つ受け付ける ([`Files::host_accept`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_accept`] と同じ
    /// - 後: 受け付けた接続 @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_accept(&mut self, listener: &HostListener) -> Answer<Option<HostSocket>> {
        self.files.host_accept(listener)
    }

    /// 届いている内容を読む ([`Files::host_receive`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_receive`] と同じ
    /// - 後: 読んだ長さ @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_receive(&mut self, socket: &HostSocket, out: &mut [u8]) -> Answer<usize> {
        self.files.host_receive(socket, out)
    }

    /// 相手へ送る ([`Files::host_send`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_send`] と同じ
    /// - 後: 相手の列の後ろに入る @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_send(&mut self, socket: &HostSocket, data: &[u8]) -> Answer<()> {
        self.files.host_send(socket, data)
    }

    /// 接続を閉じる ([`Files::host_close`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_close`] と同じ
    /// - 後: ゲストは届いた内容の後に終わりを読む @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_close(&mut self, socket: HostSocket) -> Answer<()> {
        self.files.host_close(socket)
    }

    /// 待ち受けをやめる ([`Files::host_unlisten`])。
    ///
    /// # 契約
    /// - 拒む: [`Files::host_unlisten`] と同じ
    /// - 後: 名前への `connect` は断られる @test(sake-linux::run a_host_peer_is_served_between_the_turns)
    /// - 変える: self.files
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn host_unlisten(&mut self, listener: HostListener) -> Answer<()> {
        self.files.host_unlisten(listener)
    }

    /// 時刻 `wall` に作った、`identity` の持つ、権限 `mode` の空のディレクトリに居て、標準の入出力だけが開いている、`program` を動かす
    /// プロセスのファイル。読んだ時刻は `reading` の通りに残す。
    ///
    /// # 契約
    /// - 拒む: 標準の入出力を開けないか、実行ファイルを置けなければ、その理由
    /// - 後: 記述子 0 は読む端、1 と 2 は書く端。動いているプログラムは、根からの名前なら `program` の名前に、他は `/bin` にある @test(files_match_linux)
    ///
    /// 篩型で絞らない: 権限はどの値でも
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
        // (番号 1 と始めの親は実行の外に居る)
        files.overlook(Process(1));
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
        Ok(Disk { files, started: now })
    }

    /// 名前解決の設定 (`/etc/resolv.conf`) を置く。外への口を引き受ける呼ぶ側が、その内容を持つ。
    ///
    /// # 契約
    /// - 拒む: 置けなければ、その理由
    /// - 後: ゲストが読める @test(sake-linux disk::tests::the_resolver_is_told)
    pub fn resolve_with(&mut self, contents: &[u8]) -> Answer<()> {
        self.files.supply(b"/etc/resolv.conf", SYSTEM, ACCOUNTS_MODE, contents)
    }

    /// 今のプロセスを写した、番号 `child` のプロセスのファイルを作り、`/proc` に見せる。
    ///
    /// # 契約
    /// - 拒む: もう居る番号なら内部の食い違い
    /// - 後: 子は親と同じ開いたものを分け合い、`/proc/<番号>` がある @test(processes_behave_like_linux)
    /// - 変える: self
    pub(crate) fn fork(&mut self, child: Process) -> Answer<()> {
        self.files.fork(child)?;
        self.files.reveal(child, SYSTEM)
    }

    /// 記述子 `fd` の指す、外への口。
    ///
    /// # 契約
    /// - 拒む: 開いていなければその理由
    /// - 後: 標準の入出力か、その写しなら口、他は `None` @test(files_match_linux)
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    pub(crate) fn port(&self, fd: u32) -> Answer<Option<Port>> {
        Ok(self.files.beyond(fd.cast_signed())?.map(|outside| match outside {
            INPUT => Port::Input,
            OUTPUT => Port::Output(Stream::Out),
            // (`new` の付けた三つの番号の残り)
            _ => Port::Output(Stream::Err),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_starts_in_an_empty_directory() {
        let disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
        let shown = disk.files.stat_current().unwrap();
        // (tmpfs の空のディレクトリの大きさは 40 バイト: `.` と `..` で 20 ずつ)
        assert_eq!((shown.mode, shown.links, shown.size, shown.owner), (0o755, 2, 40, sake_files::Identity { user: 7, group: 8 }));
        assert_eq!(disk.files.open_between(0..=i32::MAX), [0, 1, 2]);
    }

    proptest::proptest! {
        #[test]
        fn the_resolver_is_told(last in 1u8..) {
            let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
            let told = format!("nameserver 192.0.2.{last}\n");
            disk.resolve_with(told.as_bytes()).unwrap();
            let how = sake_files::Open { access: Access::Read, status: sake_files::Status::NONE, create: sake_files::Create::No, link: sake_files::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
            let fd = disk.files.open(sake_files::Path::here(b"/etc/resolv.conf"), how).unwrap();
            let mut read = [0; 64];
            let count = disk.files.read(fd, &mut read).unwrap();
            proptest::prop_assert_eq!(read.get(..count), Some(told.as_bytes()));
        }
    }

    #[test]
    fn the_users_are_named() {
        let identity = Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 };
        let mut disk = home(identity, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
        for (path, expected) in [(&b"/etc/passwd"[..], "root:x:0:0:root:/root:/bin/sh\nsake:x:7:8:sake:/home/sake:/bin/sh\n"), (b"/etc/group", "root:x:0:\nsake:x:8:\n"), (b"/etc/hosts", "127.0.0.1\tlocalhost\n127.0.1.1\tsake\n")] {
            let how = sake_files::Open { access: Access::Read, status: sake_files::Status::NONE, create: sake_files::Create::No, link: sake_files::LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
            let fd = disk.files.open(sake_files::Path::here(path), how).unwrap();
            let mut read = [0; 128];
            let count = disk.files.read(fd, &mut read).unwrap();
            assert_eq!(read.get(..count), Some(expected.as_bytes()));
        }
        // (syslog は動いていないので、その口は無い)
        let socket = disk.files.socket(sake_files::SocketKind::Datagram, sake_files::Status::NONE, false).unwrap();
        assert_eq!(disk.files.connect(socket, sake_files::SocketName::File(b"/dev/log")), Err(sake_files::Failure::Refused(sake_files::Refusal::NoEntry)));
    }

    #[test]
    fn a_shared_temporary_directory_is_there() {
        let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"/tmp/x/guest", contents: b"x" }).unwrap();
        let shown = disk.files.stat(sake_files::Path::here(b"/tmp"), true).unwrap();
        assert_eq!((shown.mode, shown.owner), (0o1777, SYSTEM));
    }

    #[test]
    fn a_directory_for_sockets_is_shared() {
        let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
        disk.host_directory(b"/tmp/.X11-unix").unwrap();
        let shown = disk.files.stat(sake_files::Path::here(b"/tmp/.X11-unix"), true).unwrap();
        assert_eq!((shown.mode, shown.owner), (0o1777, SYSTEM));
    }

    #[test]
    fn a_program_is_at_the_name_it_was_called_by() {
        let shown = |name: &CStr| {
            let mut disk = home(Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 }, WallClock::FIXED, Executable { name, contents: b"x" }).unwrap();
            String::from_utf8(disk.files.link_target(sake_files::Path::here(b"/proc/self/exe")).unwrap().into_owned()).unwrap()
        };
        assert_eq!([c"guest", c"../x/guest", c"/opt/a//guest", c"/home/sake/guest"].map(shown), ["/bin/guest", "/bin/guest", "/opt/a/guest", "/home/sake/guest"]);
    }

    #[test]
    fn files_keep_the_time_of_the_last_tick() {
        let at = |nanos: u64| {
            let time = stamp(WallClock { utc: WallClock::EPOCH_1970 + nanos / WALL_UNIT, bias: -540 });
            (time.seconds, time.nanos)
        };
        assert_eq!([0, TICK - WALL_UNIT, TICK, 1_000_000_000 + 2 * TICK + WALL_UNIT].map(at), [(0, 0), (0, 0), (0, 4_000_000), (1, 8_000_000)]);
    }

    #[test]
    fn the_host_puts_folders_programs_and_links() {
        proptest::proptest!(|(names in proptest::collection::btree_set("[a-z]{1,8}", 1..5), contents in proptest::collection::vec(proptest::num::u8::ANY, 0..64))| {
            let identity = Identity { user: 7, group: 8, process: 2, parent: 1, process_group: 1, session: 1 };
            let mut disk = home(identity, WallClock::FIXED, Executable { name: c"./guest", contents: b"x" }).unwrap();
            for name in &names {
                let folder = format!("/usr/{name}");
                disk.host_put(folder.as_bytes(), Hosted::Folder).unwrap();
                disk.host_put(folder.as_bytes(), Hosted::Folder).unwrap();
                let file = format!("{folder}/file");
                disk.host_put(file.as_bytes(), Hosted::Program(&contents)).unwrap();
                proptest::prop_assert!(disk.host_put(file.as_bytes(), Hosted::Program(&contents)).is_err());
                proptest::prop_assert!(disk.host_put(file.as_bytes(), Hosted::Folder).is_err());
                let link = format!("/usr/{name}.link");
                disk.host_put(link.as_bytes(), Hosted::Link(file.as_bytes())).unwrap();
                let shown = disk.files.stat(sake_files::Path::here(link.as_bytes()), true).unwrap();
                proptest::prop_assert_eq!((shown.mode, usize::try_from(shown.size).unwrap(), shown.owner), (PROGRAM_MODE, contents.len(), SYSTEM));
                proptest::prop_assert_eq!(disk.files.link_target(sake_files::Path::here(link.as_bytes())).unwrap().into_owned(), file.into_bytes());
            }
        });
    }
}
