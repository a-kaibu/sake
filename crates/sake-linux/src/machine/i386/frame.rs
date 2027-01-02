//! i386 のシグナルの枠: 置く番地と、中身の並び (arch/x86/kernel/signal_32.c と同じ)。
//!
//! 枠は高い番地から、FNSAVE の形の頭 (112 バイト) と FXSAVE の像を並べた x87・SSE の状態、戻り先の番地から始まる本体の順に置く。
//! 本体は、`SA_SIGINFO` なら siginfo と ucontext を持つ形 (rt_sigframe)、他は sigcontext だけの形 (sigframe)。

use sake_linux_core::userns::Ids;
use sake_cpu::alu::low32;
use sake_cpu::context;
use sake_cpu::fpu::Fpu;
use sake_cpu::sse::Sse;

use crate::signals::{AltStack, Cause};

/// FNSAVE の形の頭のバイト数 (108 バイトの像と、状態語と、形の印)。
pub(super) const HEADER: u32 = 112;
/// 枠の FXSAVE の像のうち、カーネルが書く前の部分 (予約とソフトウェアの欄より前)。
pub(super) const IMAGE: usize = 416;
/// FXSAVE の像を揃える境。
const IMAGE_ALIGN: u32 = 64;
/// sigcontext のバイト数。
pub(super) const CONTEXT: usize = 88;
/// sigcontext の語の数。
pub(super) const WORDS: usize = CONTEXT / 4;
/// siginfo のバイト数。
const INFO: usize = 128;
/// rt_sigframe のバイト数。
const DETAILED: u32 = 268;
/// sigframe のバイト数。
const PLAIN: u32 = 732;
/// 利用者のコードのセレクタ。
pub(super) const CODE: u16 = 0x23;
/// 利用者のデータのセレクタ。
pub(super) const DATA: u16 = 0x2B;

/// sigcontext の語の位置。
pub(super) mod word {
    pub(crate) const GS: usize = 0;
    pub(crate) const FS: usize = 1;
    pub(crate) const ES: usize = 2;
    pub(crate) const DS: usize = 3;
    pub(crate) const DI: usize = 4;
    pub(crate) const SI: usize = 5;
    pub(crate) const BP: usize = 6;
    pub(crate) const SP: usize = 7;
    pub(crate) const BX: usize = 8;
    pub(crate) const DX: usize = 9;
    pub(crate) const CX: usize = 10;
    pub(crate) const AX: usize = 11;
    pub(crate) const TRAP: usize = 12;
    pub(crate) const ERROR: usize = 13;
    pub(crate) const IP: usize = 14;
    pub(crate) const CS: usize = 15;
    pub(crate) const FLAGS: usize = 16;
    pub(crate) const SP_AT_SIGNAL: usize = 17;
    pub(crate) const SS: usize = 18;
    pub(crate) const STATE: usize = 19;
    pub(crate) const OLD_MASK: usize = 20;
    pub(crate) const CR2: usize = 21;
}

/// 枠の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// x87・SSE の状態の頭の番地。
    pub state: u32,
    /// 本体の番地。ハンドラの ESP。
    pub frame: u32,
}

/// 本体の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// siginfo と ucontext を持つ (`SA_SIGINFO`)。
    Detailed,
    /// sigcontext だけ。
    Plain,
}

impl Shape {
    /// 本体のバイト数。
    const fn len(self) -> u32 {
        match self {
            Shape::Detailed => DETAILED,
            Shape::Plain => PLAIN,
        }
    }

    /// 本体の番地 `frame` の中の、siginfo と ucontext の番地 (持たない形は 0)。
    pub(super) const fn info_and_context(self, frame: u32) -> (u32, u32) {
        match self {
            Shape::Detailed => (frame.wrapping_add(16), frame.wrapping_add(144)),
            Shape::Plain => (0, 0),
        }
    }
}

/// スタックポインタが `pointer` のときの枠の番地。`alternate` は別のスタックへ移るかの設定 (`SA_ONSTACK` の無い動作は `None`)、
/// `stack` は今の別のスタック。別のスタックを使うのに収まらなければ `None`。
///
/// # 契約
/// - 後: x87・SSE の像は 64 バイトに揃い、ハンドラの ESP に 4 を足すと 16 の倍数 @test(handlers_run_like_linux)
pub(super) fn place(pointer: u32, shape: Shape, alternate: bool, stack: AltStack) -> Option<Place> {
    let nested = stack.holds(pointer.into());
    let entering = alternate && stack.enabled() && !nested;
    let top = if entering { low32(stack.end()) } else { pointer };
    let image = top.wrapping_sub(low32(u64::try_from(context::FX_BYTES).ok()?)) & !(IMAGE_ALIGN - 1);
    let state = image.wrapping_sub(HEADER);
    let frame = (state.wrapping_sub(shape.len()).wrapping_add(4) & !15).wrapping_sub(4);
    if (nested || entering) && !stack.covers(frame.into()) { None } else { Some(Place { state, frame }) }
}

/// `words` の、小さい順のバイト。
pub(super) fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// x87・SSE の状態の頭と像 (頭の後に、像の書く部分が続く)。
///
/// # 契約
/// - 後: FNSAVE の形 (FCS と FDS はカーネルの返す今のセレクタ) と、状態語と、FXSR の形の印 0 と、FXSAVE の像の前の部分 @test(handlers_run_like_linux)
pub(super) fn state(fpu: &Fpu, sse: &Sse) -> Vec<u8> {
    let mut header = context::saved(fpu).to_vec();
    for (slot, word) in header.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
        match word {
            // FIP の次の FCS と、FDP の次の FDS の語。
            4 => *slot = u32::from(CODE).to_le_bytes(),
            6 => *slot = (0xFFFF_0000 | u32::from(DATA)).to_le_bytes(),
            _ => {}
        }
    }
    header.extend(fpu.status().to_le_bytes());
    header.extend(0_u16.to_le_bytes());
    header.extend(context::fx_saved(fpu, sse).iter().take(IMAGE));
    header
}

/// 枠の頭の並びと像の全体から読んだ x87 と SSE の状態。像の x87 の上に、頭の x87 を重ねる。
///
/// # 契約
/// - 後: MXCSR の予約のビットは落とす @test(handlers_run_like_linux)
pub(super) fn restored(header: &[u8; context::SAVE_BYTES], image: &[u8; context::FX_BYTES]) -> (Fpu, Sse) {
    let mut masked = *image;
    if let Some(field) = masked.get_mut(24..).and_then(<[u8]>::first_chunk_mut::<4>) {
        *field = (u32::from_le_bytes(*field) & context::MXCSR_MASK).to_le_bytes();
    }
    let (mut fpu, mut sse) = (Fpu::INIT, Sse::INIT);
    // (予約のビットは落としたので、断られない。断られたら初めの状態のまま)
    match context::fx_restore(&mut fpu, &mut sse, &masked) {
        Ok(()) | Err(_) => {}
    }
    context::restore(&mut fpu, header);
    (fpu, sse)
}

/// 枠に書くもの。
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// シグナルの番号。
    pub number: u8,
    /// 戻る関数。
    pub restorer: u32,
    /// シグナルの原因。
    pub cause: Cause,
    /// 受けるプロセスから見た利用者の番号の対応。
    pub users: Ids,
    /// 配る前に止めていたシグナル。
    pub blocked: u64,
    /// 配る前の別のスタックの設定。
    pub stack: AltStack,
    /// sigcontext の語。
    pub context: [u32; WORDS],
}

/// siginfo の並び。
pub(in crate::machine) fn info(number: u8, cause: Cause, users: Ids) -> Vec<u8> {
    // (kill の形は番号と利用者、子の形はそれに終了の値と使った時間、命令の失敗の形は番地)
    let (code, fields) = match cause {
        Cause::Sent { process, user } => (0, [process.number(), users.seen(user), 0, 0, 0]),
        // (SI_TKILL は -6)
        Cause::Directed { process, user } => (6_u32.wrapping_neg(), [process.number(), users.seen(user), 0, 0, 0]),
        // (SI_KERNEL)
        Cause::Kernel => (0x80, [0; 5]),
        Cause::Trapped { code, process, user } => (code, [process.number(), users.seen(user), 0, 0, 0]),
        Cause::Child { code, process, user, status, ticks } => (code, [process.number(), users.seen(user), status, ticks, 0]),
        Cause::Fault { code, address } => (code, [low32(address), 0, 0, 0, 0]),
        Cause::Rewritten { info, .. } => return info.image().to_vec(),
        // (SYS_SECCOMP は 1。32 ビットの並びは、番地・番号・命令の組の順)
        Cause::Syscall { address, number: call, architecture, .. } => (1, [low32(address), call, architecture, 0, 0]),
        // (SI_TIMER は -2)
        Cause::Timer { stamp, value, overrun } => (2_u32.wrapping_neg(), [stamp.id, overrun, low32(value), 0, 0]),
        Cause::Ready { code, band, fd } => (code, [band, fd.cast_unsigned(), 0, 0, 0]),
    };
    let mut out = bytes(&[number.into(), cause.errno().into(), code]);
    out.extend(bytes(&fields));
    out.resize(INFO, 0);
    out
}

/// 本体 `shape` の、番地 `frame` に書く部分。組は、本体の先頭からの位置とバイト。
///
/// # 契約
/// - 後: ハンドラの戻り先・引数・siginfo と ucontext (形による)・止めていたシグナル・戻る命令の並び @test(handlers_run_like_linux)
pub(super) fn body(shape: Shape, frame: u32, written: Frame) -> Vec<(u32, Vec<u8>)> {
    let [low, high] = [low32(written.blocked), low32(written.blocked >> 32)];
    match shape {
        Shape::Detailed => {
            let (info_at, context_at) = shape.info_and_context(frame);
            let mut out = bytes(&[written.restorer, written.number.into(), info_at, context_at]);
            out.extend(info(written.number, written.cause, written.users));
            out.extend(bytes(&[0, 0, low32(written.stack.start), written.stack.flags, low32(written.stack.size)]));
            out.extend(bytes(&written.context));
            out.extend(bytes(&[low, high]));
            // mov $173, %eax; int $0x80 (戻る命令の目印)
            out.extend([0xB8, 0xAD, 0, 0, 0, 0xCD, 0x80, 0]);
            vec![(0, out)]
        }
        Shape::Plain => {
            let mut head = bytes(&[written.restorer, written.number.into()]);
            head.extend(bytes(&written.context));
            // pop %eax; mov $119, %eax; int $0x80
            let tail = vec![0x58, 0xB8, 0x77, 0, 0, 0, 0xCD, 0x80];
            vec![(0, head), (720, high.to_le_bytes().to_vec()), (724, tail)]
        }
    }
}
