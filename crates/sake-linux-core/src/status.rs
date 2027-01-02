//! `/proc/<番号>/status` の内容 (Linux の `proc_pid_status`)。
//!
//! 機械の様子の欄は、CPU が一つで、節が一つで、大きいページを使わず、命令の投機の弱さを持たない機械のもの。

use std::ops::Range;
use sake_num::{Absent, OrAbsent};

/// 能力の番号の最後 (Linux 6.8 の `CAP_LAST_CAP`) までの全部。
const EVERY_CAPABILITY: u64 = (1 << 41) - 1;
/// ページの大きさ。
const PAGE: u64 = 4096;
/// 一つのページ表が受け持つ範囲の大きさ: 一番下の段、その上、その上。最も上の段は数えない。
const TABLE_REACHES: [u64; 3] = [1 << 21, 1 << 30, 1 << 39];

/// 番地の順に並ぶ、置いた所 `ranges` を引くページ表の数。
///
/// # 契約
/// - 前: 範囲は空でなく、番地の順で、重ならない @caller
/// - 後: 段ごとに、置いた所に掛かる受け持ちの範囲の数の和 @test(sake-linux-core status::tests::tables_cover_what_is_placed)
#[must_use]
pub fn tables(ranges: &[Range<u64>]) -> u64 {
    let mut found = 0_u64;
    for reach in TABLE_REACHES {
        // (次に数える表の番号)
        let mut next = 0_u64;
        for Range { start, end } in ranges {
            let first = start.checked_div(reach).absent(Absent::DividedByZero, 0).max(next);
            let after = end.saturating_sub(1).checked_div(reach).absent(Absent::DividedByZero, 0).saturating_add(1);
            found = found.saturating_add(after.saturating_sub(first));
            next = next.max(after);
        }
    }
    found
}

/// 対応づけた範囲一つの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// 長さ。
    pub length: u64,
    /// 書ける。
    pub writable: bool,
    /// 実行できる。
    pub executable: bool,
    /// 下へ伸びるスタック。
    pub stack: bool,
    /// 他のプロセスと分け合う。
    pub shared: bool,
}

/// 終わっていないプロセスのメモリの量 (バイト)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    /// 対応づけた量。
    pub size: u64,
    /// これまでの対応づけた量の最大。
    pub largest: u64,
    /// 置いたページの量のうち、分け合わないもの。
    pub own: u64,
    /// 置いたページの量のうち、分け合うもの。
    pub shared: u64,
    /// これまでの置いたページの量の最大。
    pub most: u64,
    /// データ。
    pub data: u64,
    /// スタック。
    pub stack: u64,
    /// 実行できる所。
    pub executable: u64,
    /// ページ表。
    pub tables: u64,
    /// メモリに固定した量。
    pub locked: u64,
}

impl Sizes {
    /// 範囲 `area` を足す。
    ///
    /// # 契約
    /// - 後: 量に足し、スタックはスタックに、書けず実行できる所は実行に、他の書ける分け合わない所はデータに数える @test(sake-linux-core status::tests::areas_are_counted_by_what_they_allow)
    pub const fn add(&mut self, area: Mapped) {
        self.size = self.size.saturating_add(area.length);
        if area.stack {
            self.stack = self.stack.saturating_add(area.length);
        } else if area.executable && !area.writable {
            self.executable = self.executable.saturating_add(area.length);
        } else if area.writable && !area.shared {
            self.data = self.data.saturating_add(area.length);
        }
    }
}

/// 生死と、そのときだけあるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// 終わっていない。
    Alive {
        /// `State` の欄の文字。
        activity: Activity,
        /// 作るものから外す権限。
        umask: u16,
        /// 記述子の表の大きさ。
        descriptors: u32,
        /// メモリの量。
        sizes: Sizes,
        /// 命令の区画の番地の範囲の長さ (ページの境まで広げたもの)。
        text: u64,
    },
    /// 終わって、親が受け取るのを待っている。
    Ended,
}

/// 進み具合。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    /// 順番が来れば進む。
    Running,
    /// シグナルで中断できる待ち。
    Sleeping,
    /// 中断できない待ち。
    Uninterruptible,
    /// ジョブ制御で止まっている。
    Stopped,
    /// 追う側を待って止まっている。
    Traced,
}

/// 内容にするプロセスの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report<'a> {
    /// 名前 (終わりの 0 より前)。
    pub name: &'a [u8],
    /// 生死。
    pub life: Life,
    /// プロセスの番号。
    pub process: u32,
    /// 内容にするスレッドの番号。長のスレッドはプロセスの番号と同じ。
    pub thread: u32,
    /// 親の番号。
    pub parent: u32,
    /// 追っているプロセスの番号 (無ければ 0)。
    pub tracer: u32,
    /// プロセスグループ。
    pub group: u32,
    /// セッション。
    pub session: u32,
    /// 利用者 (実・実効・保存・ファイルの番号は同じ)。
    pub user: u32,
    /// グループ (同じく四つは同じ)。
    pub user_group: u32,
    /// 利用者の名前空間の権限を全て持つか。
    pub capable: bool,
    /// 始めのものでない名前空間に居るか。居れば番号 0 は権限を意味しない。
    pub named: bool,
    /// この利用者の、残っているシグナルの数。
    pub queued: u64,
    /// 残せるシグナルの数の上限。
    pub queue_limit: u64,
    /// スレッドの列に残るシグナル、プロセスの列に残るシグナル、止めているもの、無視するもの、関数へ配るもの。
    pub signals: [u64; 5],
    /// 自分から順番を譲った数と、使い切って替わった数。
    pub switches: [u64; 2],
    /// プロセスのスレッドの数。
    pub threads: u64,
    /// no_new_privs。
    pub no_new_privileges: bool,
    /// seccomp の縛りの番号 (0・1・2) と、重ねた濾過の数。
    pub seccomp: (u32, usize),
}

/// `/proc/<番号>/fdinfo/<記述子>` の内容。旗は 8 進で、前に 0 を付ける。
///
/// # 契約
/// - 後: 位置、旗、所の番号、inode の番号の四行 @test(descriptor_details_match_linux)
#[must_use]
pub fn fdinfo(Opening { position, flags, mount, inode }: Opening) -> Vec<u8> {
    format!("pos:\t{position}\nflags:\t0{flags:o}\nmnt_id:\t{mount}\nino:\t{inode}\n").into_bytes()
}

/// `fdinfo` の四つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 位置。
    pub position: i64,
    /// 開いた旗。
    pub flags: u32,
    /// ある所の番号。
    pub mount: usize,
    /// inode の番号。
    pub inode: u64,
}

/// `/proc/<番号>/statm` の内容。ページの数で、大きさ、置いた量、そのうち分け合う量、実行できる所、0、データとスタック、0。
///
/// # 契約
/// - 後: 七つの数と改行 @test(sake-linux-core status::tests::the_pages_are_counted)
#[must_use]
pub fn statm(sizes: &Sizes) -> Vec<u8> {
    let pages = |bytes: u64| bytes / PAGE;
    let resident = sizes.own.saturating_add(sizes.shared);
    let data = sizes.data.saturating_add(sizes.stack);
    format!("{} {} {} {} 0 {} 0\n", pages(sizes.size), pages(resident), pages(sizes.shared), pages(sizes.executable), pages(data)).into_bytes()
}

/// `Name` の欄 (改行と `\` は書き替える)。
fn name_line(out: &mut Vec<u8>, name: &[u8]) {
    out.extend_from_slice(b"Name:\t");
    for byte in name {
        match *byte {
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            other => out.push(other),
        }
    }
    out.push(b'\n');
}

/// 量の欄一つ (KiB を 8 桁の幅で)。
fn amount(out: &mut Vec<u8>, label: &str, bytes: u64) {
    out.extend_from_slice(format!("{label}:\t{:>8} kB\n", bytes >> 10).as_bytes());
}

/// メモリの欄。
fn memory(out: &mut Vec<u8>, sizes: Sizes, text: u64) {
    // (命令の区画の長さは、実行できる所の量まで。残りはライブラリの欄)
    let text = text.min(sizes.executable);
    let resident = sizes.own.saturating_add(sizes.shared);
    let fields = [
        ("VmPeak", sizes.largest.max(sizes.size)),
        ("VmSize", sizes.size),
        ("VmLck", sizes.locked),
        ("VmPin", 0),
        ("VmHWM", sizes.most.max(resident)),
        ("VmRSS", resident),
        ("RssAnon", sizes.own),
        ("RssFile", 0),
        ("RssShmem", sizes.shared),
        ("VmData", sizes.data),
        ("VmStk", sizes.stack),
        ("VmExe", text),
        ("VmLib", sizes.executable.saturating_sub(text)),
        ("VmPTE", sizes.tables.saturating_mul(PAGE)),
        ("VmSwap", 0),
        ("HugetlbPages", 0),
    ];
    for (label, bytes) in fields {
        amount(out, label, bytes);
    }
    out.extend_from_slice(b"CoreDumping:\t0\nTHP_enabled:\t1\nuntag_mask:\t0xffffffffffffffff\n");
}

/// `status` の内容。
///
/// # 契約
/// - 後: Linux の欄の並び。終わったプロセスには、umask とメモリの欄が無い @test(processes_behave_like_linux) @test(sake-linux-core status::tests::the_ended_have_no_memory)
#[must_use]
pub fn status(report: &Report<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    name_line(&mut out, report.name);
    let (state, umask, descriptors, held) = match report.life {
        Life::Alive { activity, umask, descriptors, sizes, text } => {
            let state = match activity {
                Activity::Running => "R (running)",
                Activity::Sleeping => "S (sleeping)",
                Activity::Uninterruptible => "D (disk sleep)",
                Activity::Stopped => "T (stopped)",
                Activity::Traced => "t (tracing stop)",
            };
            (state, Some(umask), descriptors, Some((sizes, text)))
        }
        Life::Ended => ("Z (zombie)", None, 0, None),
    };
    if let Some(mask) = umask {
        out.extend_from_slice(format!("Umask:\t{mask:04o}\n").as_bytes());
    }
    let Report { process, thread, parent, tracer, group, session, user, user_group, queued, queue_limit, threads, .. } = *report;
    out.extend_from_slice(format!("State:\t{state}\nTgid:\t{process}\nNgid:\t0\nPid:\t{thread}\nPPid:\t{parent}\nTracerPid:\t{tracer}\n").as_bytes());
    out.extend_from_slice(format!("Uid:\t{user}\t{user}\t{user}\t{user}\nGid:\t{user_group}\t{user_group}\t{user_group}\t{user_group}\n").as_bytes());
    out.extend_from_slice(format!("FDSize:\t{descriptors}\nGroups:\t \nNStgid:\t{process}\nNSpid:\t{thread}\nNSpgid:\t{group}\nNSsid:\t{session}\nKthread:\t0\n").as_bytes());
    if let Some((sizes, text)) = held {
        memory(&mut out, sizes, text);
    }
    out.extend_from_slice(format!("Threads:\t{threads}\nSigQ:\t{queued}/{queue_limit}\n").as_bytes());
    for (label, set) in ["SigPnd", "ShdPnd", "SigBlk", "SigIgn", "SigCgt"].into_iter().zip(report.signals) {
        out.extend_from_slice(format!("{label}:\t{set:016x}\n").as_bytes());
    }
    let held = if report.capable || user == 0 && !report.named { EVERY_CAPABILITY } else { 0 };
    for (label, set) in [("CapInh", 0), ("CapPrm", held), ("CapEff", held), ("CapBnd", EVERY_CAPABILITY), ("CapAmb", 0)] {
        out.extend_from_slice(format!("{label}:\t{set:016x}\n").as_bytes());
    }
    let (mode, filters) = report.seccomp;
    out.extend_from_slice(format!("NoNewPrivs:\t{}\nSeccomp:\t{mode}\nSeccomp_filters:\t{filters}\n", u8::from(report.no_new_privileges)).as_bytes());
    out.extend_from_slice(b"Speculation_Store_Bypass:\tnot vulnerable\nSpeculationIndirectBranch:\tnot affected\n");
    out.extend_from_slice(b"Cpus_allowed:\t1\nCpus_allowed_list:\t0\nMems_allowed:\t1\nMems_allowed_list:\t0\n");
    let [voluntary, involuntary] = report.switches;
    out.extend_from_slice(format!("voluntary_ctxt_switches:\t{voluntary}\nnonvoluntary_ctxt_switches:\t{involuntary}\n").as_bytes());
    out
}

#[cfg(test)]
mod tests;
