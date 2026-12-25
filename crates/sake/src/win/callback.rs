//! ゲストの関数を呼ぶ (再入): 関数の処理の途中でゲストの手続き (WndProc・TIMERPROC) を呼び、
//! 返ったら続き ([`Then`]) を処理する。
//!
//! 呼ぶとき、境界で止まったスレッドのスタック (ESP は関数の戻り先を指す) の下へ、引数の
//! 枠 ([`Arg::Frame`])、中身 ([`Arg::Block`])、引数、戻り先 (境界の入口 [`CALLBACK_RETURN`]) を積む。手続きが
//! 戻ってきたら、Windows と同じく ESP を積む前の値へ戻し (手続きの呼び出し規約の誤りを
//! 持ち越さない)、EAX を手続きの結果として続きへ渡す。続きはまた手続きを呼んでもよく、
//! 最後に元の関数の結果を返す。呼び出しはスレッドごとに入れ子にでき、内側から順に戻る。

use sake_save::Save;
use sake_num::Clamped;
use crate::win::leaf::Loans;
use crate::win::abi::{self, Guest};
use super::*;
use crate::win::args::Hwnd;

/// 手続きから戻ってくる境界の入口の番号 (`GateTarget::CallbackReturn`)。
pub const CALLBACK_RETURN: usize = 1;

/// 手続きの引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Arg {
    /// 値。
    #[save(1)]
    Value(#[save(1)] u32),
    /// 番地と同じ幅の値。32 ビットの手続きには下の 32 ビットを渡す。
    #[save(2)]
    Pointer(#[save(1)] u64),
    /// スタックに置く中身。引数はそのアドレス。
    #[save(3)]
    Block(#[save(1)] Vec<u8>),
    /// スタックに置く中身で、`pointer` バイト目の語に中身の `target` バイト目のアドレスを入れる
    /// (NCCALCSIZE_PARAMS の lppos のように、中身の中の別の構造を指す)。引数はそのアドレス。
    #[save(4)]
    Linked {
        /// 中身。
        #[save(1)]
        bytes: Vec<u8>,
        /// アドレスを入れる語の位置。
        #[save(2)]
        pointer: usize,
        /// 指す先の位置。
        #[save(3)]
        target: usize,
    },
    /// 呼ぶ関数の自分の枠のバイト数。引数ではなく、手続きに入ったときのスタックポインタをその分だけ下げる
    /// (書かずに残した所を読む手続きがあるので、深さが手続きの結果を変える)。
    #[save(5)]
    Frame(#[save(1)] u32),
    /// 引数ではなく、手続きに入ったときのスタックポインタから `far` バイト下と `near` バイト下の間を 0 で埋める (手続きの前に関数がそこを使って
    /// 残した 0)。
    #[save(6)]
    Cleared {
        /// 遠い端までの距離。
        #[save(1)]
        far: u32,
        /// 近い端までの距離。
        #[save(2)]
        near: u32,
    },
}

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 手続きの結果を関数の結果にする。
    #[save(1)]
    Result,
    /// 手続きの結果に関わらず、この値を関数の結果にする。
    #[save(2)]
    Value(#[save(1)] u32),
    /// UnhandledExceptionFilter の呼んだ未処理の例外の関数の答え ([`crate::win::kernel32::exception`])。
    #[save(3)]
    Unhandled,
    /// DispatchMessageA と UpdateWindow が送った WM_PAINT の続き ([`crate::win::user32::paint`])。
    #[save(4)]
    Painted {
        /// 描き直すウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 送った者。
        #[save(2)]
        sender: crate::win::user32::paint::PaintSender,
    },
    /// 同じ手続きへの決まった呼び出しの列の続き ([`crate::win::series`])。
    #[save(5)]
    Calls(#[save(1)] Box<crate::win::series::Calls>),
    /// ゲストのオブジェクトの方法の決まった呼び出しの列の続き ([`crate::win::series`])。
    #[save(6)]
    Methods(#[save(1)] Box<crate::win::series::Methods>),
    /// 葉の DLL の続き ([`crate::win::leaf::call`])。
    #[save(7)]
    Leaf(#[save(1)] crate::win::leaf::Resume),
    /// 葉の DLL の裏のスレッドの手続きの続き ([`crate::win::leaf::Hooks::serve`])。
    #[save(8)]
    Service,
    /// CreateWindowExA の続き。
    #[save(9)]
    Create {
        /// 作っているウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        #[save(2)]
        step: CreateStep,
    },
    /// WindowFromPoint の送った WM_NCHITTEST の答え ([`crate::win::user32::frompoint`])。
    #[save(10)]
    FromPoint {
        /// 尋ねたウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 画面の点。
        #[save(2)]
        pt: crate::win::user32::Point,
    },
    /// クリップボードの関数の続き ([`crate::win::user32::clipboard`])。
    #[save(11)]
    Clipboard(#[save(1)] Box<crate::win::user32::clipboard::ClipStep>),
    /// SetErrorInfo・GetErrorInfo が情報の関数を呼んだ続き ([`crate::win::ole32::errinfo::returned`])。
    #[save(12)]
    ErrorInfo(#[save(1)] crate::win::ole32::errinfo::Step),
    /// EnumWindows の次のウィンドウ ([`crate::win::user32::enumerate`])。
    #[save(13)]
    Enumerate,
    /// EnumFontFamiliesExA の次の書体 ([`crate::win::gdi32::text::fontlist`])。
    #[save(14)]
    Fonts,
    /// RICHEDIT の EM_STREAMIN が文書の呼び返しを呼んだ続き ([`crate::win::user32::derived::stream::returned`])。
    #[save(15)]
    Stream(#[save(1)] Box<crate::win::user32::derived::stream::Streaming>),
    /// 順に送るメッセージの列の続き ([`crate::win::user32::seq`])。
    #[save(16)]
    Sequence,
    /// メッセージの取り出しの続き (WM_NCHITTEST・WM_SETCURSOR の戻り)。
    #[save(17)]
    Retrieve(#[save(1)] crate::win::user32::retrieve::Retrieve),
    /// DLL の初期化の関数と TLS の関数 ([`Windows::notices`]) の、`next` 番目からを呼ぶ。
    #[save(18)]
    Notify {
        /// 関数に渡す理由。
        #[save(1)]
        reason: crate::win::TlsReason,
        /// 次に呼ぶ関数の番号。
        #[save(2)]
        next: u32,
        /// 呼び終えた後。
        #[save(3)]
        after: After,
    },
    /// 実行中に読み込むか放すゲストの DLL の DllMain の戻り ([`crate::win::kernel32::dynamic`])。
    #[save(19)]
    Library,
    /// FLS の後始末の関数を順に呼ぶ ([`crate::win::kernel32::fls`])。
    #[save(20)]
    Fls {
        /// 残りの関数と値。
        #[save(1)]
        pending: Vec<FlsCleanup>,
        /// 呼び終えた後。
        #[save(2)]
        done: FlsDone,
    },
    /// DialogBoxParamA の続き ([`crate::win::user32::dialog::step`])。
    #[save(21)]
    Dialog {
        /// 作っているダイアログ。
        #[save(1)]
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        #[save(2)]
        step: crate::win::user32::dialog::DialogStep,
    },
    /// DefDlgProcA がダイアログの手続きを呼んだ続き ([`crate::win::user32::dialog::def_dlg_returned`])。
    #[save(22)]
    DefDlg {
        /// ダイアログ。
        #[save(1)]
        hwnd: Hwnd,
        /// メッセージ。
        #[save(2)]
        message: u32,
        /// 引数。
        #[save(3)]
        wparam: u32,
        /// 引数。
        #[save(4)]
        lparam: u32,
    },
    /// DestroyWindow の続き。
    #[save(23)]
    Destroy(#[save(1)] Box<crate::win::user32::Destruction>),
}

/// 続き一つの大きさの上限 (バイト)。手続きを呼ぶたびに続きを一つ積むので、一つの腕の欄が増えると全ての呼び出しの確保が増える
/// (今の最も大きいものに合わせる)。これより大きい続きは箱に入れる。
const THEN_BYTES: usize = 56;
const _: () = assert!(core::mem::size_of::<Then>() <= THEN_BYTES, "手続きが戻った後の続きが大きすぎる (大きい腕を箱に入れる)");

/// FLS の後始末の関数の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct FlsCleanup {
    /// 後始末の関数 (`FlsAlloc` に渡したもの)。
    #[save(1)]
    pub function: u32,
    /// 渡す値 (スレッドがその番号に置いた 0 でない値)。
    #[save(2)]
    pub value: u64,
}

/// FLS の後始末を呼び終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum FlsDone {
    /// 関数 (`FlsFree`) の結果としてこの値を返す。
    #[save(1)]
    Return(#[save(1)] u32),
    /// 眠っているファイバー (記録の番地) を消す続き (`DeleteFiber`)。
    #[save(2)]
    Fiber(#[save(1)] u32),
    /// スレッドかプロセスの終わりの続き。
    #[save(3)]
    End(#[save(1)] Ending),
}

/// スレッドかプロセスの終わり (FLS の後始末の後に DLL へ知らせて終える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Ending {
    /// DLL_THREAD_DETACH を知らせてスレッドをこの終了コードで終える。
    #[save(1)]
    Thread(#[save(1)] u32),
    /// DLL_PROCESS_DETACH を知らせてプロセスをこの終了コードで終える。
    #[save(2)]
    Process(#[save(1)] u32),
}

/// 知らせ終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// スレッドの開始関数 (最初のスレッドなら実行ファイルの入口) へ移る。
    #[save(1)]
    Start,
    /// スレッド (DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) をこの終了コードで終わらせる。
    #[save(2)]
    Exit(#[save(1)] u32),
}

/// CreateWindowExA が送るメッセージ (送る順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum CreateStep {
    /// WM_GETMINMAXINFO (重なるウィンドウだけ。WM_NCCREATE の前に送る)。
    #[save(1)]
    MinMax,
    /// WM_NCCREATE。
    #[save(2)]
    NcCreate,
    /// WM_NCCALCSIZE。
    #[save(3)]
    NcCalcSize,
    /// WM_CREATE。
    #[save(4)]
    Create,
    /// WM_SIZE。
    #[save(5)]
    Size,
    /// WM_MOVE。
    #[save(6)]
    Move,
}

/// ゲストの関数の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callback {
    /// 呼ぶ関数 (stdcall)。
    pub target: u32,
    /// 引数 (左から)。
    pub args: Vec<Arg>,
    /// 戻った後の続き。
    pub then: Then,
}

/// 呼び出し中の手続きの記録。
#[derive(Clone, Debug, Save)]
pub(super) struct Saved {
    #[save(1)]
    then: Then,
    /// 元の関数から戻るときの枠。
    #[save(2)]
    frame: Frame,
    /// 積む前の ESP。
    #[save(3)]
    esp: u32,
    /// [`Arg::Block`] を置いたアドレスと長さ (引数の順)。
    #[save(4)]
    blocks: Vec<(Va, usize)>,
}

/// 4 バイトの境へ切り上げた長さ。
fn padded(len: usize) -> Option<u32> {
    u32::try_from(len).ok()?.checked_add(3).map(|len| len & !3)
}

/// ゲストの関数を呼ぶ枠をスタックへ書く: 引数の中身を置き、`entry` に戻り先、その上に値を順に書く。
/// (閉包の中で `?` を続けて書くと Flux が止まるので、名前のある関数にする。)
#[flux_rs::spec(fn(&mut abi::Batch, &[(Va, Vec<u8>)], Va, u32, &[u32]) -> Result<(), MemFault>)]
fn push_frame(mem: &mut abi::Batch<'_, '_>, placed: &[(Va, Vec<u8>)], entry: Va, return_gate: u32, values: &[u32]) -> Result<(), MemFault> {
    for (at, bytes) in placed {
        mem.write(*at, bytes)?;
    }
    mem.write_u32(entry, return_gate)?;
    let mut at = entry;
    for value in values {
        at = at.wrapping_add(4);
        mem.write_u32(at, *value)?;
    }
    Ok(())
}

impl Windows {
    /// 関数の処理の結果を反映する。`frame` は元の関数から戻るときの枠。
    pub(super) fn reply(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, reply: Reply) -> Result<(), End> {
        self.pages_settled(env);
        match reply {
            Reply::Return(value) => self.resume(env, thread, frame, value),
            Reply::Return64(value) => self.resume64(env, thread, frame, value),
            Reply::ReturnSingle(bits) => self.resume_single(env, thread, frame, bits),
            Reply::Block(pending) => {
                if pending.leaves_port() && !self.own.kernel32.ports.idle() {
                    super::kernel32::ports::blocks(&mut self.own.kernel32, self.core.process, env, thread)?;
                }
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending = Some((pending, frame));
                Ok(())
            }
            Reply::Ended => Ok(()),
            Reply::Raise(exception) => self.raise(env, thread, exception),
            Reply::Call(callback) => self.call_guest(env, thread, frame, callback),
            Reply::Seh(request) => self.seh(env, thread, frame, request),
            Reply::Fiber(record) => self.switch_fiber(env, thread, frame, record),
        }
    }

    /// ゲストの関数を呼ぶ。
    fn call_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, callback: Callback) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        if self.wide_code(callback.target) {
            if let Err(fault) = self.enter_wide(env, thread, callback.target, &callback.args)? {
                return self.raise(env, thread, access_violation(cpu.eip, fault));
            }
            let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            entry.callbacks.push(Saved { then: callback.then, frame, esp, blocks: Vec::new() });
            env.kernel.continue_thread(thread)?;
            return Ok(());
        }
        let mut top = Va::new(esp);
        let mut blocks = Vec::new();
        let mut values = Vec::new();
        for arg in &callback.args {
            match arg {
                Arg::Value(value) => values.push(*value),
                Arg::Pointer(value) => values.push(crate::win::calls::return_words_64(*value).0),
                Arg::Frame(bytes) => top = top.wrapping_add(bytes.wrapping_neg()),
                Arg::Cleared { .. } => {}
                Arg::Block(bytes) | Arg::Linked { bytes, .. } => {
                    top = top.wrapping_add(padded(bytes.len()).ok_or(state("引数の中身が大きすぎる"))?.wrapping_neg());
                    blocks.push((top, bytes.len()));
                    values.push(top.get());
                }
            }
        }
        let mut placed = Vec::new();
        let mut block_at = blocks.iter();
        for arg in &callback.args {
            let (bytes, link) = match arg {
                Arg::Value(_) | Arg::Pointer(_) | Arg::Frame(_) | Arg::Cleared { .. } => continue,
                Arg::Block(bytes) => (bytes.clone(), None),
                Arg::Linked { bytes, pointer, target } => (bytes.clone(), Some((*pointer, *target))),
            };
            let (at, _) = *block_at.next().ok_or(state("引数の中身の置き場所"))?;
            let mut bytes = bytes;
            if let Some((pointer, target)) = link {
                let offset = u32::try_from(target).map_err(|_| state("引数の中身の中の位置"))?;
                bytes.get_mut(pointer..pointer.saturating_add(4)).ok_or(state("引数の中身の中の位置"))?.copy_from_slice(&at.wrapping_add(offset).get().to_le_bytes());
            }
            placed.push((at, bytes));
        }
        let return_gate = GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(u32::clamped(CALLBACK_RETURN)));
        let count = u32::try_from(values.len()).map_err(|_| state("引数の数"))?;
        let entry = top.wrapping_add(count.wrapping_add(1).wrapping_mul(4).wrapping_neg());
        for arg in &callback.args {
            if let Arg::Cleared { far, near } = arg {
                let len = usize::try_from(far.saturating_sub(*near)).map_err(|_| state("消す所の長さ"))?;
                placed.push((entry.wrapping_add(far.wrapping_neg()), vec![0; len]));
            }
        }
        let written = abi::batch(self.core.process, env, |mem| push_frame(mem, &placed, entry, return_gate, &values))?;
        if let Err(fault) = written {
            return self.raise(env, thread, access_violation(cpu.eip, fault));
        }
        let entry_state = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        entry_state.callbacks.push(Saved { then: callback.then, frame, esp, blocks });
        entry_state.cpu.set_reg(Reg::Esp, entry.get());
        entry_state.cpu.eip = callback.target;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// ゲストの手続きが境界の入口 [`CALLBACK_RETURN`] へ戻ってきた。
    pub(super) fn callback_returned(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let Some(saved) = entry.callbacks.pop() else {
            // 呼んでいない所へ戻ってきた。そこに命令は無い。
            let eip = entry.cpu.eip;
            return self.raise(env, thread, violation(eip, eip, Touch::Execute));
        };
        let result = entry.cpu.reg(Reg::Eax);
        entry.cpu.set_reg(Reg::Esp, saved.esp);
        let mut contents = Vec::new();
        for (at, len) in &saved.blocks {
            let mut bytes = vec![0; *len];
            let read = abi::read_into(self.core.process, env, *at, &mut bytes).or_fault()?;
            if read.is_err() {
                // 手続きがスタックを壊した。中身は手続きに渡したままとみなさず、例外にする。
                return self.raise(env, thread, violation(saved.frame.ret, at.get(), Touch::Read));
            }
            contents.push(bytes);
        }
        let reply = user32::api::then(loans, (&mut *self, &mut *env), thread, saved.then, result, &contents)?;
        self.reply(env, thread, saved.frame, reply)
    }
}
