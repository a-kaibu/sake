//! 任意の状態から任意の 64 ビットの命令を一つだけ、実 CPU の別のプロセスで実行する。
//!
//! 子のプロセスを ptrace で止めておき、レジスタを全て入れ替え、一命令だけ進めて、止まった理由とレジスタを読む。
//! 分岐・例外・RSP の変更を含むどの命令も試せる (子が持つのは写しのメモリと、[`MAPS`] の頁だけ)。

use std::ops::Range;
use std::ptr::NonNull;

use crate::PAGE;

/// 整数の割り算の例外を表す SIGFPE の `si_code` (Linux の asm-generic/siginfo.h)。
const FPE_INTDIV: libc::c_int = 1;

/// 子の決まった番地に置く頁の並び。
#[derive(Clone, Copy, Debug)]
pub struct Map {
    /// 最初の番地。
    pub at: u64,
    /// バイト数 (頁の倍数)。
    pub len: usize,
    /// 子が書けるか。
    pub write: bool,
    /// 子が命令として実行できるか。
    pub execute: bool,
}

impl Map {
    /// `addr` がこの並びの中なら、先頭からの距離。
    #[must_use]
    pub fn offset(&self, addr: u64) -> Option<usize> {
        usize::try_from(addr.checked_sub(self.at)?).ok().filter(|at| *at < self.len)
    }
}

/// 命令を置く頁。
pub const CODE: Map = Map { at: 0x5000_0000, len: PAGE, write: false, execute: true };
/// 読み書きする頁。
pub const DATA: Map = Map { at: 0x6000_0000, len: 4 * PAGE, write: true, execute: false };
/// 読むだけの頁 ([`DATA`] のすぐ後。その後には頁が無い)。
pub const FROZEN: Map = Map { at: 0x6000_4000, len: PAGE, write: false, execute: false };
/// 全ての並び。
pub const MAPS: [Map; 3] = [CODE, DATA, FROZEN];

/// 命令の前後の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// 命令の中の番号の順の汎用レジスタ。
    pub regs: [u64; 16],
    pub rip: u64,
    pub flags: u64,
    pub fs_base: u64,
    pub gs_base: u64,
    pub xmm: [u128; 16],
    pub mxcsr: u32,
    pub x87: X87State,
}

/// x87 の状態 (FXSAVE の 64 ビットの形の欄)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct X87State {
    pub control: u16,
    pub status: u16,
    /// 縮めたタグ (空きでない物理的なレジスタのビットが 1)。
    pub tags: u8,
    pub opcode: u16,
    pub ip: u64,
    pub data: u64,
    /// ST(0) から ST(7) の 80 ビットの値。
    pub stack: [[u8; 10]; 8],
}

/// 一命令進めた後に止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 命令を終えた。
    Done,
    /// INT3 (#BP)。
    Breakpoint,
    /// 頁の例外 (#PF) と、その番地。
    Page(u64),
    /// 一般の保護の例外 (#GP)。
    Protection,
    /// スタックの例外 (#SS)。
    Stack,
    /// 割り算の例外 (#DE)。
    Divide,
    /// x87 か SSE の浮動小数点の例外 (#MF・#XM。OS はどちらも同じ信号にする)。
    Float,
    /// 定義されていない命令 (#UD)。
    Invalid,
}

/// 止めてある子のプロセス。作ったスレッドだけが動かせる (ptrace の決まり)。
pub struct Traced {
    child: libc::pid_t,
    /// [`MAPS`] と同じ内容を親から読み書きする所。
    pages: [NonNull<u8>; MAPS.len()],
    /// [`MAPS`] の外で、子が自分のために持つメモリの範囲。
    own: Vec<Range<u64>>,
}

/// 子に [`MAPS`] の他の頁を残さない番地の範囲の終わり (4 GiB)。
const LOW: usize = 1 << 32;

/// `/proc/<pid>/maps` の中身から、[`MAPS`] の外の範囲。スタックは触れられると下へ伸びるので、伸びうる所も含める。
fn own_ranges(maps: &str) -> Vec<Range<u64>> {
    /// スタックが伸びうる大きさ (`ulimit -s` の既定の 8 MiB と、その手前の隙間)。
    const GROWS: u64 = 16 << 20;
    let mut own = Vec::new();
    for line in maps.lines() {
        let (range, rest) = line.split_once(' ').unwrap();
        let (start, end) = range.split_once('-').unwrap();
        let [start, end] = [start, end].map(|at| u64::from_str_radix(at, 16).unwrap());
        if start >= LOW as u64 {
            own.push(if rest.ends_with("[stack]") { start - GROWS..end } else { start..end });
        }
    }
    own
}

/// 共有の頁を作る。
fn shared(len: usize) -> NonNull<u8> {
    // SAFETY: 新しい無名のマッピングを求めるだけで、既存のメモリには触れない。
    let page = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED | libc::MAP_ANONYMOUS, -1, 0) };
    assert_ne!(page, libc::MAP_FAILED, "mmap に失敗した");
    NonNull::new(page.cast()).expect("mmap は null を返さない")
}

/// 子の側: 親から引き継いだ低い番地の頁を全て外し、共有の頁を決まった番地へ移し、親を待って止まる。親の他の試験は 32 ビットの
/// 番地に頁を作るので、残すと、無いはずの番地への書き込みが成功する。確保もロックもせず、失敗したら終わる。
///
/// # Safety
///
/// fork した直後の子だけが呼ぶ。
unsafe fn stand_by(pages: &[NonNull<u8>; MAPS.len()]) -> ! {
    // SAFETY: 子の番地空間だけを変える。実行ファイル・スタック・ヒープ・共有の頁は 4 GiB より上にある (位置独立の実行ファイル)。mremap は MAPS の番地に既にあった対応づけを置き換えるが、子はこの後
    // その番地のほかの内容を使わない。
    unsafe {
        if libc::munmap(std::ptr::null_mut(), LOW) != 0 {
            libc::_exit(5);
        }
        for (map, page) in MAPS.iter().zip(pages) {
            let to = map.at as *mut libc::c_void;
            let moved = libc::mremap(page.as_ptr().cast(), map.len, map.len, libc::MREMAP_MAYMOVE | libc::MREMAP_FIXED, to);
            let prot = libc::PROT_READ | if map.write { libc::PROT_WRITE } else { 0 } | if map.execute { libc::PROT_EXEC } else { 0 };
            if moved != to || libc::mprotect(to, map.len, prot) != 0 {
                libc::_exit(2);
            }
        }
        // start_child はコアを残さないようにダンプを禁じるが、禁じたままだと root でない親は子の /proc/<pid>/maps を読めない。この子の
        // 信号は親が ptrace で全て受けるので、許してもコアは残らない。
        if libc::prctl(libc::PR_SET_DUMPABLE, 1, 0, 0, 0) != 0 || libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 || libc::ptrace(libc::PTRACE_TRACEME, 0, 0, 0) != 0 {
            libc::_exit(3);
        }
        libc::raise(libc::SIGSTOP);
        libc::_exit(4)
    }
}

impl Traced {
    /// # Panics
    ///
    /// 子を作れないか、ptrace が許されない環境なら。
    #[must_use]
    pub fn new() -> Traced {
        let pages = MAPS.map(|map| shared(map.len));
        assert!(pages.iter().all(|page| page.as_ptr() as usize >= LOW) && Traced::new as fn() -> Traced as usize >= LOW, "子が外す範囲に、子の使う頁がある");
        // SAFETY: 子は stand_by だけを呼び、確保もロックもせずに終わる。
        let child = unsafe { crate::start_child(|| stand_by(&pages)) };
        let mut traced = Traced { child, pages, own: Vec::new() };
        let status = crate::changed(traced.child);
        assert!(libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP, "子を ptrace で止められない: {status:#x}");
        let maps = std::fs::read_to_string(format!("/proc/{}/maps", traced.child)).unwrap();
        traced.own = own_ranges(&maps);
        traced
    }

    /// `addr` が、[`MAPS`] の外で子が自分のために持つメモリ (スタックやライブラリ) か。そこでは例外が起きない。
    #[must_use]
    pub fn owns(&self, addr: u64) -> bool {
        self.own.iter().any(|range| range.contains(&addr))
    }

    /// 正準の番地が 57 ビットの CPU か (OS が 5 段のページ表を使うとき)。48 ビットで正準でない最初の番地に触れて確かめる。
    ///
    /// # Panics
    ///
    /// 子が思わぬ信号で止まるか、終われば。
    pub fn wide(&mut self) -> bool {
        // mov al, [rax]
        self.page(0)[..2].copy_from_slice(&[0x8A, 0x00]);
        let mut state = State { regs: [1 << 47; 16], rip: CODE.at, flags: 0x202, mxcsr: 0x1F80, ..State::default() };
        self.step(&mut state) == Stop::Page(1 << 47)
    }

    /// 番目 `index` の頁の並び ([`MAPS`] の順) の内容。
    ///
    /// # Panics
    ///
    /// `index` が [`MAPS`] の外なら。
    pub const fn page(&mut self, index: usize) -> &mut [u8] {
        // SAFETY: この値が持つ共有の頁で、借用は `self` に結びつく。子は step の間しか動かず、step は `&mut self` を取る。
        unsafe { std::slice::from_raw_parts_mut(self.pages[index].as_ptr(), MAPS[index].len) }
    }

    /// `state` から一命令だけ進め、止まった後の状態を `state` に入れて、止まった理由を返す。例外なら `state` は例外の時点の
    /// もの。`state.rip` の命令は SYSCALL・SYSENTER・INT n であってはならない (子が OS を呼ぶ)。
    ///
    /// # Panics
    ///
    /// 子が思わぬ信号で止まるか、終われば。
    pub fn step(&mut self, state: &mut State) -> Stop {
        // SAFETY: 整数だけの構造体で、全て 0 は正しい値。
        let mut regs: libc::user_regs_struct = unsafe { std::mem::zeroed() };
        self.request(libc::PTRACE_GETREGS, (&raw mut regs).cast());
        [
            regs.rax, regs.rcx, regs.rdx, regs.rbx, regs.rsp, regs.rbp, regs.rsi, regs.rdi, regs.r8, regs.r9, regs.r10, regs.r11, regs.r12, regs.r13, regs.r14,
            regs.r15,
        ] = state.regs;
        (regs.rip, regs.eflags, regs.fs_base, regs.gs_base) = (state.rip, state.flags, state.fs_base, state.gs_base);
        // SAFETY: 整数だけの構造体で、全て 0 は正しい値。
        let mut float: libc::user_fpregs_struct = unsafe { std::mem::zeroed() };
        self.request(libc::PTRACE_GETFPREGS, (&raw mut float).cast());
        for (words, value) in float.xmm_space.as_chunks_mut::<4>().0.iter_mut().zip(state.xmm) {
            *words = [value, value >> 32, value >> 64, value >> 96].map(|word| (word & 0xFFFF_FFFF) as u32);
        }
        float.mxcsr = state.mxcsr;
        (float.cwd, float.swd, float.ftw, float.fop) = (state.x87.control, state.x87.status, u16::from(state.x87.tags), state.x87.opcode);
        (float.rip, float.rdp) = (state.x87.ip, state.x87.data);
        for (words, value) in float.st_space.as_chunks_mut::<4>().0.iter_mut().zip(state.x87.stack) {
            let mut slot = [0; 16];
            slot[..10].copy_from_slice(&value);
            for (word, bytes) in words.iter_mut().zip(slot.as_chunks::<4>().0) {
                *word = u32::from_le_bytes(*bytes);
            }
        }
        self.request(libc::PTRACE_SETFPREGS, (&raw mut float).cast());
        // システムコールの途中ではない (やり直しをさせない)。
        regs.orig_rax = u64::MAX;
        self.request(libc::PTRACE_SETREGS, (&raw mut regs).cast());
        self.request(libc::PTRACE_SINGLESTEP, std::ptr::null_mut());
        let status = crate::changed(self.child);
        assert!(libc::WIFSTOPPED(status), "子が終わった: {status:#x}");
        // SAFETY: 整数と番地だけの構造体で、全て 0 は正しい値。
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        self.request(libc::PTRACE_GETSIGINFO, (&raw mut info).cast());
        self.request(libc::PTRACE_GETREGS, (&raw mut regs).cast());
        self.request(libc::PTRACE_GETFPREGS, (&raw mut float).cast());
        for (words, value) in float.xmm_space.as_chunks::<4>().0.iter().zip(&mut state.xmm) {
            *value = words.iter().rev().fold(0, |value, word| value << 32 | u128::from(*word));
        }
        state.mxcsr = float.mxcsr;
        state.x87 = X87State { control: float.cwd, status: float.swd, tags: float.ftw as u8, opcode: float.fop, ip: float.rip, data: float.rdp, stack: [[0; 10]; 8] };
        for (words, value) in float.st_space.as_chunks::<4>().0.iter().zip(&mut state.x87.stack) {
            value.copy_from_slice(&words.map(u32::to_le_bytes).as_flattened()[..10]);
        }
        state.regs = [
            regs.rax, regs.rcx, regs.rdx, regs.rbx, regs.rsp, regs.rbp, regs.rsi, regs.rdi, regs.r8, regs.r9, regs.r10, regs.r11, regs.r12, regs.r13, regs.r14,
            regs.r15,
        ];
        (state.rip, state.flags, state.fs_base, state.gs_base) = (regs.rip, regs.eflags, regs.fs_base, regs.gs_base);
        // 番地を持たない例外を、OS は SI_KERNEL の信号として送る。
        let kernel = info.si_code == libc::SI_KERNEL;
        match (info.si_signo, kernel) {
            (libc::SIGTRAP, true) => Stop::Breakpoint,
            (libc::SIGTRAP, false) => Stop::Done,
            (libc::SIGSEGV, true) => Stop::Protection,
            // SAFETY: SIGSEGV の siginfo は番地を持つ。
            (libc::SIGSEGV, false) => Stop::Page(unsafe { info.si_addr() } as u64),
            (libc::SIGBUS, _) => Stop::Stack,
            (libc::SIGFPE, _) if info.si_code == FPE_INTDIV => Stop::Divide,
            (libc::SIGFPE, _) => Stop::Float,
            (libc::SIGILL, _) => Stop::Invalid,
            (signal, _) => panic!("思わぬ信号 {signal} (si_code {})", info.si_code),
        }
    }

    /// 子への ptrace の要求。
    fn request(&self, what: libc::c_uint, data: *mut libc::c_void) {
        // SAFETY: 止まっている自分の子への要求で、`data` は呼ぶ側が要求に合う型の場所を渡す (この型の中だけで使う)。
        let answer = unsafe { libc::ptrace(what, self.child, std::ptr::null_mut::<libc::c_void>(), data) };
        assert_ne!(answer, -1, "ptrace {what}: {}", std::io::Error::last_os_error());
    }
}

impl Default for Traced {
    fn default() -> Traced {
        Traced::new()
    }
}

impl Drop for Traced {
    fn drop(&mut self) {
        // SAFETY: 自分の子を終わらせて待ち、自分の共有の頁を外す。
        unsafe {
            libc::kill(self.child, libc::SIGKILL);
            libc::waitpid(self.child, std::ptr::null_mut(), 0);
            for (map, page) in MAPS.iter().zip(self.pages) {
                libc::munmap(page.as_ptr().cast(), map.len);
            }
        }
    }
}
