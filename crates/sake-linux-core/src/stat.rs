//! `/proc/<番号>/stat` の一行 (Linux の `do_task_stat`)。

use crate::schedule::Exit;

/// 資源の上限が無いときの値。
const UNLIMITED: u64 = u64::MAX;
/// 子が終わったときに親へ送るシグナル (SIGCHLD)。
const EXIT_SIGNAL: i64 = 17;
/// 既定の優先度の、`priority` の欄の値。
const PRIORITY: i64 = 20;
/// 欄に出るシグナル (1 から 31)。
const SHOWN_SIGNALS: u64 = 0x7fff_ffff;

/// `flags` の欄の旗 (`include/linux/sched.h`)。
const PF_EXITING: u64 = 0x4;
const PF_POSTCOREDUMP: u64 = 0x8;
const PF_FORKNOEXEC: u64 = 0x40;
const PF_SIGNALED: u64 = 0x400;
const PF_NOFREEZE: u64 = 0x8000;

/// 二つの番地 (先頭と終わり)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// 先頭。
    pub start: u64,
    /// 終わり (含まない)。
    pub end: u64,
}

/// 終わっていないプロセスのメモリの様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// 対応づけたバイト数。
    pub size: u64,
    /// 内容を置いてあるページの数。
    pub resident: u64,
    /// 実行できる区画の内容。
    pub code: Span,
    /// 最も後ろの区画の内容。
    pub data: Span,
    /// 最初のスタックポインタ。
    pub stack: u64,
    /// brk の初めの値。
    pub heap: u64,
    /// 引数の文字列。
    pub arguments: Span,
    /// 環境の文字列。
    pub environment: Span,
}

/// 進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// 順番が来れば進む (R)。
    Running,
    /// シグナルで中断できる待ち (S)。
    Sleeping,
    /// 中断できない待ち (D)。vfork の親。
    Uninterruptible,
    /// ジョブ制御で止まっている (T)。
    Stopped,
    /// 追う側を待って止まっている (t)。
    Traced,
}

/// 生きているか、終わったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// 終わっていない。
    Alive(Activity, Memory),
    /// 終わって、親が受け取るのを待っている (Z)。
    Ended(Exit),
}

/// プロセスの制御端末。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terminal {
    /// 装置の番号。
    pub device: u32,
    /// 前面のプロセスグループ。
    pub foreground: u32,
}

/// 一行にするプロセスの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status<'a> {
    /// 番号。
    pub process: u32,
    /// 名前 (終わりの 0 より前)。
    pub name: &'a [u8],
    /// 生死。
    pub life: Life,
    /// 親の番号。
    pub parent: u32,
    /// プロセスグループ。
    pub group: u32,
    /// セッション。
    pub session: u32,
    /// 制御端末。
    pub terminal: Option<Terminal>,
    /// 写されてから、実行するファイルを入れ替えたか。
    pub executed: bool,
    /// 自分と受け取った子の、ページを置いて続けた失敗の数。
    pub faults: [u64; 2],
    /// 自分と受け取った子の、利用者の命令の時間 (clock_t の刻み)。
    pub ticks: [u64; 2],
    /// 始まった時刻 (起動からの clock_t の刻み)。
    pub started: u64,
    /// スレッドに残っているシグナル。番号 1 が最下位のビット。
    pub pending: u64,
    /// 止めているシグナル。
    pub blocked: u64,
    /// 無視するシグナル。
    pub ignored: u64,
    /// 関数へ配るシグナル。
    pub caught: u64,
    /// nice 値。
    pub nice: i8,
    /// プロセスのスレッドの数。
    pub threads: u64,
}

/// `status` の一行 (改行まで)。欄は 52。
///
/// # 契約
/// - 後: Linux の欄の並び。名前はそのまま括弧に入れる @test(processes_behave_like_linux) @test(sake-linux-core stat::tests::a_line_has_every_field)
#[must_use]
pub fn line(status: &Status<'_>) -> Vec<u8> {
    let forked = if status.executed { 0 } else { PF_FORKNOEXEC };
    let (state, flags, memory, asleep, exit) = match status.life {
        Life::Alive(Activity::Running, memory) => (b'R', forked, memory, false, 0),
        Life::Alive(Activity::Sleeping, memory) => (b'S', forked, memory, true, 0),
        Life::Alive(Activity::Uninterruptible, memory) => (b'D', forked, memory, true, 0),
        Life::Alive(Activity::Stopped, memory) => (b'T', forked, memory, true, 0),
        Life::Alive(Activity::Traced, memory) => (b't', forked, memory, true, 0),
        Life::Ended(exit) => {
            let signaled = match exit {
                Exit::Code(_) => 0,
                Exit::Signal(_) => PF_SIGNALED,
            };
            (b'Z', forked | signaled | PF_EXITING | PF_POSTCOREDUMP | PF_NOFREEZE, Memory::default(), true, exit.word())
        }
    };
    let [faults, children_faults] = status.faults;
    let [ticks, children_ticks] = status.ticks;
    let mut out = format!("{} (", status.process).into_bytes();
    out.extend_from_slice(status.name);
    out.extend_from_slice(b") ");
    out.push(state);
    let fields = [status.parent, status.group, status.session];
    for field in fields {
        out.extend_from_slice(format!(" {field}").as_bytes());
    }
    // (tty_nr と tpgid)
    let terminal = match status.terminal {
        Some(Terminal { device, foreground }) => format!(" {device} {foreground}"),
        None => " 0 -1".to_owned(),
    };
    out.extend_from_slice(terminal.as_bytes());
    let counts = [flags, faults, children_faults, 0, 0, ticks, 0, children_ticks, 0];
    for field in counts {
        out.extend_from_slice(format!(" {field}").as_bytes());
    }
    // (priority・nice・num_threads・itrealvalue)
    out.extend_from_slice(format!(" {} {} {} 0", PRIORITY.saturating_add(status.nice.into()), status.nice, status.threads).as_bytes());
    let memory_fields = [
        status.started,
        memory.size,
        memory.resident,
        UNLIMITED,
        memory.code.start,
        memory.code.end,
        memory.stack,
        // (kstkesp と kstkeip は、core を書き出す間だけ出る)
        0,
        0,
        status.pending & SHOWN_SIGNALS,
        status.blocked & SHOWN_SIGNALS,
        status.ignored & SHOWN_SIGNALS,
        status.caught & SHOWN_SIGNALS,
        u64::from(asleep),
        0,
        0,
    ];
    for field in memory_fields {
        out.extend_from_slice(format!(" {field}").as_bytes());
    }
    // (exit_signal・processor・rt_priority・policy・blkio の遅れ・gtime・cgtime)
    out.extend_from_slice(format!(" {EXIT_SIGNAL} 0 0 0 0 0 0").as_bytes());
    let rest = [memory.data.start, memory.data.end, memory.heap, memory.arguments.start, memory.arguments.end, memory.environment.start, memory.environment.end, u64::from(exit)];
    for field in rest {
        out.extend_from_slice(format!(" {field}").as_bytes());
    }
    out.push(b'\n');
    out
}

#[cfg(test)]
mod tests;
