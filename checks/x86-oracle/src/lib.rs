//! 短い命令列を実 CPU (x86-64 の Linux) で実行する。
//!
//! 32 ビットの命令のうち、64 ビットモードでも同じバイト列が同じ意味を持つもの
//! (レジスタとフラグの演算、`[rbx + disp]` のメモリオペランド、文字列命令) だけを扱う。
//! 命令の前後でレジスタとフラグを [`State`] と出し入れする。
#![cfg(all(target_arch = "x86_64", target_os = "linux"))]

use std::ptr::NonNull;

pub mod sail;
pub mod traced;
pub mod x64;
pub mod x87;

/// 命令の前後のレジスタとフラグ。レジスタは命令の中の番号の順で、ESP の欄は使わない。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub regs: [u32; 8],
    pub flags: u64,
}

/// 命令の前に、[`State`] (r12 が指す) からフラグとレジスタを入れる。
const PROLOGUE: &[u8] = &[
    0x53, // push rbx
    0x55, // push rbp
    0x41, 0x54, // push r12
    0x49, 0x89, 0xFC, // mov r12, rdi
    0x41, 0xFF, 0x74, 0x24, 0x20, // push qword [r12+32]
    0x9D, // popfq
    0x41, 0x8B, 0x04, 0x24, // mov eax, [r12]
    0x41, 0x8B, 0x4C, 0x24, 0x04, // mov ecx, [r12+4]
    0x41, 0x8B, 0x54, 0x24, 0x08, // mov edx, [r12+8]
    0x41, 0x8B, 0x5C, 0x24, 0x0C, // mov ebx, [r12+12]
    0x41, 0x8B, 0x6C, 0x24, 0x14, // mov ebp, [r12+20]
    0x41, 0x8B, 0x74, 0x24, 0x18, // mov esi, [r12+24]
    0x41, 0x8B, 0x7C, 0x24, 0x1C, // mov edi, [r12+28]
];

/// 命令の後に、レジスタとフラグを [`State`] へ戻し、呼び出し側の規約どおりに復帰する。
const EPILOGUE: &[u8] = &[
    0x41, 0x89, 0x04, 0x24, // mov [r12], eax
    0x41, 0x89, 0x4C, 0x24, 0x04, // mov [r12+4], ecx
    0x41, 0x89, 0x54, 0x24, 0x08, // mov [r12+8], edx
    0x41, 0x89, 0x5C, 0x24, 0x0C, // mov [r12+12], ebx
    0x41, 0x89, 0x6C, 0x24, 0x14, // mov [r12+20], ebp
    0x41, 0x89, 0x74, 0x24, 0x18, // mov [r12+24], esi
    0x41, 0x89, 0x7C, 0x24, 0x1C, // mov [r12+28], edi
    0x9C, // pushfq
    0x41, 0x8F, 0x44, 0x24, 0x20, // pop qword [r12+32]
    0xFC, // cld
    0x41, 0x5C, // pop r12
    0x5D, // pop rbp
    0x5B, // pop rbx
    0xC3, // ret
];

/// 一ページの大きさ。
pub const PAGE: usize = 4096;

/// 実 CPU で命令を実行する場所: 機械語を書くページと、命令が読み書きするページ。
pub struct Native {
    code: NonNull<u8>,
    scratch: NonNull<u8>,
}

fn map(prot: libc::c_int) -> NonNull<u8> {
    // SAFETY: 新しい無名のマッピングを求めるだけで、既存のメモリには触れない。
    let page = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            PAGE,
            prot,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_32BIT,
            -1,
            0,
        )
    };
    assert_ne!(page, libc::MAP_FAILED, "mmap に失敗した");
    NonNull::new(page.cast()).expect("mmap は null を返さない")
}

impl Native {
    #[must_use]
    pub fn new() -> Self {
        Self {
            code: map(libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC),
            scratch: map(libc::PROT_READ | libc::PROT_WRITE),
        }
    }

    /// 命令が読み書きするページのアドレス。4 GiB より下にある。
    ///
    /// # Panics
    ///
    /// ページが 4 GiB より上にあれば (MAP_32BIT が効かない環境)。
    #[must_use]
    pub fn scratch_addr(&self) -> u32 {
        u32::try_from(self.scratch.as_ptr() as usize).expect("MAP_32BIT のアドレスは 32 ビットに収まる")
    }

    /// 命令が読み書きするページの内容。
    pub const fn scratch(&mut self) -> &mut [u8] {
        // SAFETY: `scratch` はこの値が持つ読み書きできる一ページで、借用は `self` に結びつく。
        unsafe { std::slice::from_raw_parts_mut(self.scratch.as_ptr(), PAGE) }
    }

    /// `instruction` を一度実行する。
    ///
    /// # Safety
    ///
    /// `instruction` は実 CPU の上でそのまま走る。呼び出し側は、`state` の値で実行したとき、
    /// 命令が `State` のレジスタと `scratch` のページ以外のメモリに触れず、分岐も例外 (割り算の
    /// 例外・特権命令・不正な命令) も起こさず、命令列の終わりへ進むことを保証する。フラグには
    /// 状態フラグと DF だけを渡す。どれかが破れると、プロセスのメモリを壊すか、プロセスが落ちる。
    ///
    /// # Panics
    ///
    /// 前後の命令列と合わせた長さが一ページを超えれば。
    pub unsafe fn run(&mut self, instruction: &[u8], state: &mut State) {
        let total = PROLOGUE.len() + instruction.len() + EPILOGUE.len();
        assert!(total <= PAGE);
        // SAFETY: `code` はこの値が持つ書き込める一ページ。
        let code = unsafe { std::slice::from_raw_parts_mut(self.code.as_ptr(), PAGE) };
        code[..PROLOGUE.len()].copy_from_slice(PROLOGUE);
        code[PROLOGUE.len()..PROLOGUE.len() + instruction.len()].copy_from_slice(instruction);
        code[PROLOGUE.len() + instruction.len()..total].copy_from_slice(EPILOGUE);
        // SAFETY: ページには上で書いた完結した関数がある。System V の規約で第一引数 (rdi) に
        // `State` を受け取り、呼び出し先保存のレジスタと DF を元に戻して復帰する。
        let entry: extern "sysv64" fn(*mut State) = unsafe { std::mem::transmute(self.code.as_ptr()) };
        entry(state);
    }
}

thread_local! {
    /// SIGFPE (#XM・#MF) で命令を飛ばして続ける先の番地。SIGFPE は起こしたスレッドに届くので、スレッドごとに持つ
    /// (試験が並んで走っても互いの行き先を書き換えない)。
    static RESUME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// このスレッドで SIGFPE が起きた。
    static TRAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// SIGFPE を受けたら、命令を飛ばして [`RESUME`] から続ける (MXCSR の例外のフラグは、戻るときに信号の枠から
/// 戻る値に入っている)。
extern "C" fn resume_after_fpe(_: libc::c_int, _: *mut libc::siginfo_t, context: *mut libc::c_void) {
    let context = context.cast::<libc::ucontext_t>();
    // SAFETY: SA_SIGINFO の三つ目の引数は、信号を受けたスレッドの ucontext_t を指す。
    unsafe {
        (*context).uc_mcontext.gregs[libc::REG_RIP as usize] = RESUME.get().cast_signed();
    }
    TRAPPED.set(true);
}

impl Native {
    /// [`Native::run`] と同じく `instruction` を一度実行するが、SIGFPE が起きたら命令列の `resume` バイト目から
    /// 続ける。SIGFPE が起きたら `true`。
    ///
    /// # Safety
    ///
    /// [`Native::run`] と同じ。加えて `resume` は命令の境で、そこから続けても同じ約束を守る。
    ///
    /// # Panics
    ///
    /// [`Native::run`] と同じく、命令列が一ページを超えれば。信号の受け手を置けなければ。
    pub unsafe fn run_catching(&mut self, instruction: &[u8], resume: usize, state: &mut State) -> bool {
        static INSTALLED: std::sync::Once = std::sync::Once::new();
        INSTALLED.call_once(|| {
            // SAFETY: 信号の受け手を一度だけ入れる。受け手は ucontext の RIP とスレッドごとの const 初期化の変数だけを触る。
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = resume_after_fpe as *const () as usize;
                action.sa_flags = libc::SA_SIGINFO;
                libc::sigemptyset(&raw mut action.sa_mask);
                assert_eq!(libc::sigaction(libc::SIGFPE, &raw const action, std::ptr::null_mut()), 0);
            }
        });
        let at = self.code.as_ptr() as u64 + (PROLOGUE.len() + resume) as u64;
        RESUME.set(at);
        TRAPPED.set(false);
        // SAFETY: 呼び出し側の約束どおり。
        unsafe { self.run(instruction, state) };
        TRAPPED.get()
    }
}

/// `body` を子のプロセスで実行し、終わるのを待った `waitpid` の状態。
///
/// 子はコアを残さない: 命令の例外で落ちるのは調べたい答えで、落ちるたびにコアの受け手 (GitHub の runner では
/// systemd-coredump) が起動すると一つに約 20 ミリ秒かかり、SIGILL を調べる約 1 万の列で 3 分半になっていた。
///
/// # Safety
///
/// 複数のスレッドを持つプロセスから fork した子の約束: `body` は確保もロックもせず、`_exit` か信号で終わる。
///
/// # Panics
///
/// fork・waitpid に失敗すれば。
pub unsafe fn in_child(body: impl FnOnce()) -> libc::c_int {
    // SAFETY: 呼び出し側の約束どおり。
    changed(unsafe { start_child(body) })
}

/// `body` を実行する子のプロセスを始める。子はコアを残さない。
///
/// # Safety
///
/// [`in_child`] と同じ。
unsafe fn start_child(body: impl FnOnce()) -> libc::pid_t {
    // SAFETY: 子は `body` を実行して終わるだけで、親の状態に触れない (呼び出し側の約束)。
    unsafe {
        let child = libc::fork();
        assert!(child >= 0, "fork できない");
        if child == 0 {
            if libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0 {
                body();
            }
            libc::_exit(1);
        }
        child
    }
}

/// 自分の子 `child` の状態が変わる (終わるか、ptrace で止まる) のを待つ。
fn changed(child: libc::pid_t) -> libc::c_int {
    let mut status = 0;
    // SAFETY: 自分の子を待つだけ。
    assert_eq!(unsafe { libc::waitpid(child, &raw mut status, 0) }, child, "子を待てない");
    status
}

impl Default for Native {
    fn default() -> Native {
        Native::new()
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: どちらも `map` が返した一ページで、この値だけが持っている。
        unsafe {
            libc::munmap(self.code.as_ptr().cast(), PAGE);
            libc::munmap(self.scratch.as_ptr().cast(), PAGE);
        }
    }
}
