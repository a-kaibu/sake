//! `sake pipe`: Linux のコマンドの標準出力を Mac のコマンドの標準入力につなぎ、一つの kome の `Kernel` の上で交互に進める。
//!
//! スレッドは使わない。読む側を先に進め、何も届いていなければ書く側を進める。パイプに [`CAPACITY`] 以上たまったら書く側を止める。

use std::ffi::CString;
use std::io;
use std::path::Path;
use std::process::ExitCode;

use sake::host::{Clock, Console, Control, StorageError, Stream, Written, WallClock, Work};
use sake::run::Reference;
use sake_host_native::NativeHost;
use sake_linux::disk::{Executable, home};
use sake_linux::machine::{I386, Machine as _};
use sake_linux::stack::{Contents, Identity};
use sake_mac::input::{Arrival, Input, Span};

use crate::input::StandardInput;
use crate::{NOT_EXITED, USAGE, read};

mod channel;
use channel::Channel;

/// 使い方。
pub(crate) const HELP: &str = "  sake pipe <Linux の実行ファイル> [引数…] -- <Mac の実行ファイル> [引数…]";

/// 書く側を止める、たまった長さ (Linux のパイプの大きさ)。
const CAPACITY: usize = 65_536;

/// 標準出力をパイプへ向けた、書く側のホスト。
struct Writing<'a> {
    host: &'a mut NativeHost,
    channel: &'a mut Channel,
}

impl Clock for Writing<'_> {
    fn now(&mut self) -> kome::Instant {
        self.host.now()
    }

    fn wall(&mut self) -> WallClock {
        self.host.wall()
    }

    fn sleep_until(&mut self, at: kome::Instant) {
        self.host.sleep_until(at);
    }

    fn ran(&mut self, work: Work) {
        self.host.ran(work);
    }
}

impl Console for Writing<'_> {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        match stream {
            Stream::Out => Ok(self.channel.push(bytes)),
            Stream::Err => self.host.write(stream, bytes),
        }
    }
}

impl Control for Writing<'_> {
    fn begin(&mut self) -> kome::InstanceId {
        self.host.begin()
    }

    fn halted(&mut self) -> bool {
        self.host.halted()
    }
}

/// `args` を `--` の前後の、二つのコマンドに分ける。
fn split(args: &[String]) -> Option<(&[String], &[String])> {
    let at = args.iter().position(|word| word == "--")?;
    let (first, rest) = args.split_at(at);
    let second = rest.get(1..)?;
    (!first.is_empty() && !second.is_empty()).then_some((first, second))
}

/// 終わり方を標準エラーへ書く必要があれば書いて、シェルと同じ終了コードにする。
fn linux_code(end: &sake_linux::end::End) -> u8 {
    use sake_linux::end::End;
    match end {
        End::Exited(code) => *code,
        End::Signaled(signal) => signal.number().saturating_add(128),
        end @ (End::Unsupported(_) | End::BadImage(_) | End::ArgumentsTooLong | End::Aborted(_) | End::Host(_)) => {
            eprintln!("sake: Linux: {end:?}");
            NOT_EXITED
        }
    }
}

fn mac_code(end: sake_mac::end::End) -> u8 {
    use sake_mac::end::End;
    match end {
        End::Exited(code) => code,
        End::Signaled(signal) => signal.number().saturating_add(128),
        End::Refused(_) | End::ArgumentsTooLong | End::Unsupported(_) | End::Aborted(_) | End::Host(_) => {
            eprintln!("sake: Mac: {end:?}");
            NOT_EXITED
        }
    }
}

/// 二つの段を終わりまで進めて、それぞれの終了コードを返す。
fn run(first: &[String], second: &[String]) -> Result<(u8, u8), ExitCode> {
    let failed = |what: &str, why: &dyn std::fmt::Debug| {
        eprintln!("sake: {what}: {why:?}");
        ExitCode::from(NOT_EXITED)
    };
    let (Some(writer_path), Some(reader_path)) = (first.first(), second.first()) else { return Err(ExitCode::from(USAGE)) };
    let writer_exe = read(Path::new(writer_path))?;
    let reader_exe = read(Path::new(reader_path))?;
    let mut host = NativeHost::new(std::path::PathBuf::new());
    let mut channel = Channel::default();
    let mut stdin = StandardInput::new(io::stdin());

    let owned: Vec<CString> = first.iter().map(|word| CString::new(word.as_str())).collect::<Result<_, _>>().map_err(|error| failed("引数", &error))?;
    let arguments: Vec<_> = owned.iter().map(CString::as_c_str).collect();
    let Some(name) = arguments.first().copied() else { return Err(ExitCode::from(USAGE)) };
    let identity = Identity { user: 1000, group: 1000, process: std::process::id(), parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: name, arguments: &arguments, environment: &[], identity };
    let linux_options = sake_linux::run::Options { yields: true, ..Default::default() };
    let mut disk = home(identity, host.wall(), Executable { name, contents: &writer_exe }).map_err(|why| failed("ファイルの木", &why))?;

    // 一つのカーネル。
    let mut reference = Reference;
    let mut machine = I386::new(&mut reference);
    let region = machine.begin();
    let mut spaces = sake_linux::run::spaces(&mut host, region, linux_options.limits).map_err(|why| failed("カーネル", &why))?;
    let mut linux = sake_linux::run::Processes::load(&mut spaces, &mut Writing { host: &mut host, channel: &mut channel }, &mut stdin, &mut disk, machine, contents, linux_options)
        .map_err(|why| failed("Linux", &why))?;

    let mac_options = sake_mac::run::Options::default();
    let words: Vec<&[u8]> = second.iter().map(String::as_bytes).collect();
    let contents = sake_mac::stack::Contents { path: reader_path.as_bytes(), arguments: &words, environment: &[] };
    let mut files = sake_mac::home::files().map_err(|why| failed("標準の記述子", &why))?;
    let mut mac = sake_mac::run::Process::load(&mut spaces, &mut files, &reader_exe, contents, mac_options).map_err(|why| failed("Mac", &why))?;
    let mut executor = Reference;

    let (mut written, mut read_end) = (None, None);
    let mut reader_waits = false;
    let mut writer_waits = false;
    loop {
        if let (Some(written), Some(read_end)) = (written, read_end) {
            return Ok((written, read_end));
        }
        // 読む側を先に進める。
        if read_end.is_none() && !(reader_waits && channel.is_starved()) {
            reader_waits = false;
            match mac.step(&mut spaces, &mut host, &mut channel, &mut executor, &mut files, mac_options) {
                Ok(sake_mac::run::Progress::Ran) => {}
                Ok(sake_mac::run::Progress::Waiting) => reader_waits = true,
                Ok(sake_mac::run::Progress::Over(end)) | Err(end) => {
                    read_end = Some(mac_code(end));
                    channel.abandon();
                }
            }
            if !reader_waits {
                continue;
            }
        }
        if written.is_none() && channel.len() < CAPACITY {
            if writer_waits {
                stdin.wait(None).map_err(|why| failed("標準入力", &why))?;
            }
            writer_waits = false;
            match linux.advance(&mut spaces, &mut Writing { host: &mut host, channel: &mut channel }, &mut stdin, &mut disk, linux_options) {
                Ok(sake_linux::run::Progress::Ran) => {}
                Ok(sake_linux::run::Progress::Waiting) => writer_waits = stdin.wait(Some(Span::from_nanos(0))).map_err(|why| failed("標準入力", &why))? == Arrival::Nothing,
                Ok(sake_linux::run::Progress::Over(end)) | Err(end) => {
                    written = Some(linux_code(&end));
                    channel.close();
                }
            }
        }
    }
}

/// `args` は `sake pipe` の後ろの引数。終了コードは、後ろの段のもの。
pub(crate) fn main(args: &[String]) -> Result<ExitCode, ExitCode> {
    let Some((first, second)) = split(args) else {
        eprintln!("sake: 使い方:\n{HELP}");
        return Err(ExitCode::from(USAGE));
    };
    let (_, last) = run(first, second)?;
    Ok(ExitCode::from(last))
}
