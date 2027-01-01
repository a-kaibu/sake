//! PTRACE_SETSIGINFO で追う側の書いた siginfo。

use super::Layout;

/// siginfo のバイト数。
const IMAGE: usize = 128;
/// 64 ビットのカーネルが持つ siginfo のバイト数。
const KEPT: usize = 48;
/// 番号・errno・code の後ろの語の数 (64 ビットのカーネルが持つ分)。
const WORDS: usize = 9;
/// `si_code`: カーネルが送った。
const FROM_KERNEL: i32 = 0x80;
/// `si_code`: 待ち行列の入出力の知らせ (SI_SIGIO)。
const FROM_IO: i32 = -5;
/// `si_code`: タイマーが鳴った (SI_TIMER)。
const FROM_TIMER: i32 = -2;
/// `si_code`: 別のスレッドの execve (SI_DETHREAD)。これ以上 0 以下の値は知られている。
const DETHREAD: i32 = -7;
/// `si_code`: 非同期の名前引きの終わり (SI_ASYNCNL)。
const FROM_LOOKUP: i32 = -60;
/// シグナルの番号ごとの意味を持たない正の `si_code` の上限 (NSIGPOLL)。
const POLLS: i32 = 6;

/// 欄の並び。`signo` と `code` で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Kill,
    Timer,
    Poll,
    Fault,
    MachineCheck,
    Bounds,
    ProtectionKey,
    Performance,
    Child,
    Queued,
    System,
}

/// `signo` だけの持つ正の `si_code` の上限と、その並び。持たないシグナルの上限は 0。
const fn specific(signo: u32) -> (i32, Shape) {
    match signo {
        // (SIGILL、SIGTRAP、SIGBUS、SIGFPE、SIGSEGV、SIGCHLD、SIGIO、SIGSYS)
        4 => (11, Shape::Fault),
        5 => (6, Shape::Fault),
        7 => (5, Shape::Fault),
        8 => (15, Shape::Fault),
        11 => (10, Shape::Fault),
        17 => (6, Shape::Child),
        29 => (POLLS, Shape::Poll),
        31 => (2, Shape::System),
        _ => (0, Shape::Kill),
    }
}

const fn shape(signo: u32, code: i32) -> Shape {
    if code > 0 && code < FROM_KERNEL {
        let (limit, found) = specific(signo);
        if code <= limit {
            match (signo, code) {
                (5, 6) => Shape::Performance,
                (7, 4 | 5) => Shape::MachineCheck,
                (11, 3) => Shape::Bounds,
                (11, 4) => Shape::ProtectionKey,
                _ => found,
            }
        } else if code <= POLLS {
            Shape::Poll
        } else {
            Shape::Kill
        }
    } else if code == FROM_TIMER {
        Shape::Timer
    } else if code == FROM_IO {
        Shape::Poll
    } else if code < 0 {
        Shape::Queued
    } else {
        Shape::Kill
    }
}

/// 欄の並びをカーネルが知っているか。知らなければ、64 ビットの相手は後ろのバイトが全て 0 かを確かめる。
const fn known(signo: u32, code: i32) -> bool {
    if code == FROM_KERNEL {
        true
    } else if code > 0 {
        let (limit, _) = specific(signo);
        code <= if limit > 0 { limit } else { POLLS }
    } else {
        code >= DETHREAD || code == FROM_LOOKUP
    }
}

/// 32 ビットの並びで残るビット (番号・errno・code の後ろの語ごと。欄はその直後から始まる)。
const fn kept(shape: Shape) -> [u32; WORDS] {
    const ALL: u32 = u32::MAX;
    match shape {
        Shape::Kill | Shape::Poll => [ALL, ALL, 0, 0, 0, 0, 0, 0, 0],
        Shape::Timer | Shape::Queued | Shape::System => [ALL, ALL, ALL, 0, 0, 0, 0, 0, 0],
        Shape::Fault => [ALL, 0, 0, 0, 0, 0, 0, 0, 0],
        // (si_addr_lsb は 16 ビット)
        Shape::MachineCheck => [ALL, 0xFFFF, 0, 0, 0, 0, 0, 0, 0],
        Shape::Bounds => [ALL, 0, ALL, ALL, 0, 0, 0, 0, 0],
        Shape::ProtectionKey => [ALL, 0, ALL, 0, 0, 0, 0, 0, 0],
        Shape::Performance => [ALL, ALL, ALL, ALL, 0, 0, 0, 0, 0],
        Shape::Child => [ALL, ALL, ALL, ALL, ALL, 0, 0, 0, 0],
    }
}

/// `image` の `at` 番目の語。足りないバイトは 0。
fn word(image: &[u8], at: usize) -> u32 {
    let mut bytes = [0; 4];
    for (slot, byte) in bytes.iter_mut().zip(image.iter().skip(at.saturating_mul(4))) {
        *slot = *byte;
    }
    u32::from_le_bytes(bytes)
}

/// 追う側の書いた siginfo のうち、カーネルの残すもの。語は書いた側の ABI の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rewritten {
    signo: u32,
    errno: u32,
    code: u32,
    fields: [u32; WORDS],
}

impl Rewritten {
    /// 先に読むバイト数。
    ///
    /// # 契約
    /// - 後: 32 ビットは全体の 128、64 ビットはカーネルの持つ 48 @test(sake-linux-core ptrace::tests::written_siginfo_keeps_what_linux_keeps)
    #[must_use]
    pub const fn length(layout: Layout) -> usize {
        match layout {
            Layout::I386 => IMAGE,
            Layout::X64 | Layout::Arm64 => KEPT,
        }
    }

    /// 呼んだ側の並びのバイト `image` (長さは [`Rewritten::length`]) を読む。
    ///
    /// # 契約
    /// - 後: 32 ビットは番号と code の並びの欄だけを残し、64 ビットは 48 バイトまでを残す @test(sake-linux-core ptrace::tests::written_siginfo_keeps_what_linux_keeps)
    #[must_use]
    pub fn read(layout: Layout, image: &[u8]) -> Self {
        let [signo, errno, code] = [word(image, 0), word(image, 1), word(image, 2)];
        // (64 ビットは、欄の前の詰め物も残る)
        let masks = match layout {
            Layout::I386 => kept(shape(signo, code.cast_signed())),
            Layout::X64 | Layout::Arm64 => [u32::MAX; WORDS],
        };
        let mut fields = [0; WORDS];
        for (at, (slot, mask)) in (3..).zip(fields.iter_mut().zip(masks)) {
            *slot = word(image, at) & mask;
        }
        Self { signo, errno, code, fields }
    }

    /// 読んだ後ろのバイトが、全て 0 でないと拒まれるか (E2BIG)。
    ///
    /// # 契約
    /// - 後: 64 ビットで、番号と code の並びをカーネルが知らないときだけ真 @test(sake-linux-core ptrace::tests::written_siginfo_keeps_what_linux_keeps)
    #[must_use]
    pub const fn checks_the_rest(self, layout: Layout) -> bool {
        matches!(layout, Layout::X64 | Layout::Arm64) && !known(self.signo, self.code.cast_signed())
    }

    /// `si_signo`。注ぎ込む番号と違えば、この siginfo は使わない。
    #[must_use]
    pub const fn signo(self) -> u32 {
        self.signo
    }

    /// 書いた側の並びの 128 バイト。
    ///
    /// # 契約
    /// - 後: 読んだ並びと同じ位置に、残した語がある @test(sake-linux-core ptrace::tests::written_siginfo_keeps_what_linux_keeps)
    #[must_use]
    pub fn image(self) -> [u8; IMAGE] {
        let mut out = [0; IMAGE];
        let words = [self.signo, self.errno, self.code].into_iter().chain(self.fields);
        for (slot, byte) in out.iter_mut().zip(words.flat_map(u32::to_le_bytes)) {
            *slot = byte;
        }
        out
    }
}
