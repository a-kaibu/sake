//! OS の機能を使うホスト: ディレクトリ一つを記憶域の根にし、実時間で待ち、標準出力へ書く。

mod names;
use names::{os_name, wtf8_name, identity, links_of, find};
mod files;
mod devices;
pub use devices::millis;
mod start;
pub use start::{MeterClock, read_program, read_fonts};
mod walk;

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

use sake_num::Clamped;
use sake_ordered::BTreeMap;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::fs::{self, OpenOptions};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use sake::host::{FileIdentity, fold_name, await_settled, Change, Clock, WallClock, Work, Console, Control, Create, Resume, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Opened, Ready, Relocate, Relocation, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};
use sake::guest::len64;
use sake::host::virtual_time::VirtualTime;
use sake::text::Wtf8;

mod disk;
mod device;
mod pipe;
mod errors;
mod sinks;
mod program;

use sake_drive::device::Device;
use self::errors::storage_error;
pub use self::pipe::Pipe;
pub use self::program::ProgramFiles;
use self::program::storage_root;

/// OS の機能を使うホスト。
#[derive(Debug)]
pub struct NativeHost {
    root: PathBuf,
    time: Time,
    open: BTreeMap<FileToken, disk::Disk>,
    next_token: u64,
    finished: VecDeque<Finished>,
    runs: Runs,
    /// 入力の機器。
    device: Device,
    /// ゲストの標準出力の行き先。
    output: Stream,
    /// ゲストの標準出力をこのプロセスの出力へ書かずに渡す先 ([`NativeHost::with_output_to`])。
    sink: Option<Rc<RefCell<Pipe>>>,
}

/// 時刻の源。
#[derive(Debug)]
enum Time {
    /// 実時間: `since` に時刻 `from` を指し、そこから実時間で進む。
    Real {
        since: std::time::Instant,
        from: Instant,
    },
    /// 仮想の時刻。同じファイルからは毎回同じ実行になる (継続ベンチ)。
    Virtual(VirtualTime),
}

impl NativeHost {
    /// 今の時刻。
    ///
    /// # 契約
    /// - 後: 実時間なら作ってからの実時間 (u64 のナノ秒の上限で止まる)、仮想なら仮想の時刻 @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    fn elapsed(&self) -> Instant {
        match self.time {
            Time::Real { since, from } => Instant::from_nanos(from.nanos().saturating_add(u64::clamped(since.elapsed().as_nanos()))),
            Time::Virtual(time) => time.now(),
        }
    }

    /// `root` を記憶域の根にするホスト。
    ///
    /// # 契約
    /// - 後: `root` (空の道筋は現在のディレクトリ `.`。`Path::parent` は名前だけの実行ファイルに空の道筋を返し、空の道筋のディレクトリは読めない) を記憶域の根にし、開いたファイルも終端も無く、時刻の起点を今にしたホスト @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(an_empty_root_is_the_current_directory)
    #[must_use]
    pub fn new(root: PathBuf) -> NativeHost {
        NativeHost {
            root: storage_root(root),
            time: Time::Real { since: std::time::Instant::now(), from: Instant::ZERO },
            open: BTreeMap::new(),
            next_token: 1,
            finished: VecDeque::new(),
            runs: Runs::default(),
            device: Device::Absent,
            output: Stream::Out,
            sink: None,
        }
    }

    /// ゲストの標準出力を、このプロセスの標準エラーへ書く (標準出力を別のことに使うコマンドのため)。
    ///
    /// # 契約
    /// - 後: ゲストの標準出力を標準エラーへ書くホスト @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    #[must_use]
    pub const fn with_output_on_stderr(mut self) -> NativeHost {
        self.output = Stream::Err;
        self
    }

    /// ゲストの標準出力を `pipe` へ書く (パイプでつないだ次の段へ)。標準エラーはこのプロセスのもののまま。
    ///
    /// # 契約
    /// - 後: 標準出力への書き込みは `pipe` が受け取るホスト @test(a_pipe_takes_the_standard_output)
    #[must_use]
    pub fn with_output_to(mut self, pipe: Rc<RefCell<Pipe>>) -> NativeHost {
        self.sink = Some(pipe);
        self
    }

    /// 時計を仮想の時刻にする: 時刻 0 から始まり、した仕事と眠りでだけ進む ([`VirtualTime`])。
    /// 入力が無ければ同じファイルから毎回同じ実行になる。
    ///
    /// # 契約
    /// - 後: 時刻を仮想の 0 にしたホスト @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    #[must_use]
    pub const fn with_virtual_clock(mut self) -> NativeHost {
        self.time = Time::Virtual(VirtualTime::ZERO);
        self
    }

    /// 読み出しなら位置から最大の長さまで読んだ内容とその長さ、書き込みなら位置へ全て書いた長さ、長さを変える要求なら長さを変えて 0。
    #[flux_rs::spec(fn(&mut Self, &Transfer) -> io::Result<(u64, Vec<u8>)>)]
    fn transfer(&mut self, transfer: &Transfer) -> io::Result<(u64, Vec<u8>)> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        match transfer {
            Transfer::Read { file, offset, len } => {
                let data = self.open.get_mut(file).ok_or_else(missing)?.read(*offset, *len)?;
                Ok((len64(data.len()), data))
            }
            Transfer::Write { file, offset, data } => {
                self.open.get_mut(file).ok_or_else(missing)?.write(*offset, data.bytes())?;
                Ok((len64(data.bytes().len()), Vec::new()))
            }
            Transfer::Resize { file, len } => {
                self.open.get_mut(file).ok_or_else(missing)?.resize(*len)?;
                Ok((0, Vec::new()))
            }
        }
    }
}

impl Transfers for NativeHost {
    /// # 契約
    /// - 後: 受けた時点で転送し、その終端 (失敗なら運んだ量 0 と失敗の番号) を取り出す列の終わりへ足す @test(the_command_records_replays_and_minimizes_a_native_run)
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match self.transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: storage_error(&error).code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    /// # 契約
    /// - 後: 何もしない (要求は受けた時点で終端していて、取消より完了が先に決まっている) @test(the_command_records_replays_and_minimizes_a_native_run)
    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    /// # 契約
    /// - 拒む: 終端が無ければ `None` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 後: 受けた順の最初の終端を取り出す @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 失敗: 何も変えない @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    /// # 契約
    /// - 後: 終端が無ければ `Idle` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)、あれば時刻 0 の `At` (要求は受けた時点で終端していて、時刻の分からない要求は無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    fn next_ready(&mut self) -> Ready {
        if self.finished.is_empty() { Ready::Idle } else { Ready::At(Instant::ZERO) }
    }

    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 終端があればすぐ戻る。無ければ `until` まで眠る (要求は受けた時点で終端するので、他に待つ要求は無い) @test(a_native_wait_without_requests_sleeps_until_the_limit)
    fn await_ready(&mut self, until: Option<Instant>) {
        let ready = self.next_ready();
        await_settled(self, ready, until);
    }
}

#[cfg(test)]
mod tests {
    use sake_harness::Scratch;
    use sake_meter::recorder::Clock as _;

    use super::{MeterClock, read_fonts, read_program};

    #[test]
    fn a_pipe_takes_the_standard_output() {
        let pipe = std::rc::Rc::new(std::cell::RefCell::new(super::Pipe::default()));
        let mut host = super::NativeHost::new(std::path::PathBuf::new()).with_output_to(pipe.clone());
        assert_eq!(sake::host::Console::write(&mut host, sake::host::Stream::Out, b"abc"), Ok(sake::host::Written::All));
        assert_eq!(pipe.borrow().pending(), b"abc");
    }

    #[test]
    fn a_closed_pipe_is_not_a_failure() {
        assert_eq!(super::devices::written(Ok(())), Ok(sake::host::Written::All));
        assert_eq!(super::devices::written(Err(std::io::ErrorKind::BrokenPipe.into())), Ok(sake::host::Written::Unread));
        assert_eq!(super::devices::written(Err(std::io::ErrorKind::Other.into())), Err(sake::host::StorageError::Failed));
    }

    #[test]
    fn the_meter_clock_moves_forward() {
        let mut clock = MeterClock::new();
        let first = clock.now_ns();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = clock.now_ns();
        assert!(second >= first.saturating_add(1_000_000), "{first} {second}");
    }

    #[test]
    fn a_program_is_read_with_the_dlls_beside_it() {
        let dir = Scratch::new("program").unwrap();
        dir.write(&[("game.com", b"MZexe".as_slice()), ("b.DLL", b"MZb".as_slice()), ("a.dll", b"MZa".as_slice()), ("readme.txt", b"text".as_slice())]).unwrap();
        std::fs::create_dir_all(dir.join("c.dll")).unwrap();
        let files = read_program(&dir.join("game.com")).unwrap();
        assert_eq!(files.image, b"MZexe");
        assert_eq!(files.file, "game.com");
        assert_eq!(files.libraries, vec![("a.dll".to_owned(), std::rc::Rc::from(&b"MZa"[..])), ("b.DLL".to_owned(), std::rc::Rc::from(&b"MZb"[..]))]);
        // 渡した実行するものは、その名前と DLL を持つ。DLL の中身は写さずに分け持つ。
        let seen = files.with(|program| (program.libraries.len(), program.exe.len(), program.libraries.iter().zip(&files.libraries).all(|(lent, (_, read))| std::rc::Rc::ptr_eq(&lent.bytes, read)))).unwrap();
        assert_eq!(seen, (2, 5, true));
        // 読めない実行ファイルはパスを書いて拒む。何も書き換えない。
        let missing = read_program(&dir.join("none.com")).unwrap_err();
        assert!(missing.contains("none.com"), "{missing}");
        assert!(dir.join("a.dll").exists());
        // 使えない名前は拒む。
        let mut odd = files.clone();
        odd.file = "ゲーム?.com".to_owned();
        assert!(odd.with(|_| ()).unwrap_err().contains("制御文字"));
        // ASCII でない名前は受ける。
        let mut japanese = files;
        japanese.file = "ゲーム.com".to_owned();
        assert_eq!(japanese.with(|program| program.exe.len()).unwrap(), 5);
    }

    #[test]
    fn machine_fonts_are_read_from_their_directory() {
        let dir = Scratch::new("fonts").unwrap();
        // フォントのファイルが無いディレクトリは拒む。
        std::fs::write(dir.join("readme.txt"), b"text").unwrap();
        assert!(read_fonts(&dir.join(".")).unwrap_err().contains("フォントのファイル"));
        assert!(read_fonts(&dir.join("none")).unwrap_err().contains("none"));
        dir.write(&[("b.TTF", b"ttf".as_slice()), ("a.ttc", b"ttc".as_slice()), ("d.FON", b"fon".as_slice())]).unwrap();
        std::fs::create_dir_all(dir.join("c.ttc")).unwrap();
        let fonts = read_fonts(&dir.join(".")).unwrap();
        assert_eq!(fonts, vec![("a.ttc".to_owned(), b"ttc".to_vec()), ("b.TTF".to_owned(), b"ttf".to_vec()), ("d.FON".to_owned(), b"fon".to_vec())]);
        assert!(dir.join("readme.txt").exists());
        // 実行するものはフォントを持つ。
        std::fs::write(dir.join("game.com"), b"MZexe").unwrap();
        let mut files = read_program(&dir.join("game.com")).unwrap();
        assert_eq!(files.with(|program| program.fonts.len()).unwrap(), 0);
        files.fonts = fonts;
        let seen = files.with(|program| program.fonts.iter().map(|font| (font.name.to_owned(), font.bytes.len())).collect::<Vec<_>>()).unwrap();
        assert_eq!(seen, vec![("a.ttc".to_owned(), 3), ("b.TTF".to_owned(), 3), ("d.FON".to_owned(), 3)]);
    }
}
