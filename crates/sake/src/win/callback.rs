//! ゲストの関数を呼ぶ (再入): 関数の処理の途中でゲストの手続き (WndProc・TIMERPROC) を呼び、
//! 返ったら続き ([`Then`]) を処理する。
//!
//! 呼ぶとき、境界で止まったスレッドのスタック (ESP は関数の戻り先を指す) の下へ、引数の
//! 枠 ([`Arg::Frame`])、中身 ([`Arg::Block`])、引数、戻り先 (境界の入口 [`CALLBACK_RETURN`]) を積む。手続きが
//! 戻ってきたら、Windows と同じく ESP を積む前の値へ戻し (手続きの呼び出し規約の誤りを
//! 持ち越さない)、EAX を手続きの結果として続きへ渡す。続きはまた手続きを呼んでもよく、
//! 最後に元の関数の結果を返す。呼び出しはスレッドごとに入れ子にでき、内側から順に戻る。

use crate::win::abi::{self, Guest};
use super::*;
use crate::win::user32::Hwnd;

/// 手続きから戻ってくる境界の入口の番号 (`GateTarget::CallbackReturn`)。
pub const CALLBACK_RETURN: usize = 1;

/// 手続きの引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 値。
    Value(u32),
    /// スタックに置く中身。引数はそのアドレス。
    Block(Vec<u8>),
    /// スタックに置く中身で、`pointer` バイト目の語に中身の `target` バイト目のアドレスを入れる
    /// (NCCALCSIZE_PARAMS の lppos のように、中身の中の別の構造を指す)。引数はそのアドレス。
    Linked {
        /// 中身。
        bytes: Vec<u8>,
        /// アドレスを入れる語の位置。
        pointer: usize,
        /// 指す先の位置。
        target: usize,
    },
    /// 呼ぶ関数の自分の枠のバイト数。引数ではなく、手続きに入ったときのスタックポインタをその分だけ下げる
    /// (書かずに残した所を読む手続きがあるので、深さが手続きの結果を変える)。
    Frame(u32),
}

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    /// 手続きの結果を関数の結果にする。
    Result,
    /// 手続きの結果に関わらず、この値を関数の結果にする。
    Value(u32),
    /// UnhandledExceptionFilter の呼んだ未処理の例外の関数の答え ([`crate::win::kernel32::exception`])。
    Unhandled,
    /// DispatchMessageA と UpdateWindow が送った WM_PAINT の続き ([`crate::win::user32::paint`])。
    Painted {
        /// 描き直すウィンドウ。
        hwnd: Hwnd,
        /// 送った者。
        sender: crate::win::user32::paint::PaintSender,
    },
    /// IDWriteFontFace::GetGlyphRunOutline の受け手の方法の続き ([`crate::win::dwrite::outline`])。
    Sink(Box<crate::win::dwrite::outline::Sink>),
    /// IDWriteTextLayout の持つゲストのオブジェクトの参照の数を変える続き ([`crate::win::dwrite::grips`])。
    Turning(crate::win::dwrite::grips::Turns),
    /// IDWriteFontFallback::MapCharacters が文字列を渡す側を呼んだ続き ([`crate::win::dwrite::mapchars::source_answered`])。
    Mapping(Box<crate::win::dwrite::mapchars::Mapping>),
    /// 音の出力装置の通知のスレッドの続き (次の通知か待ち)。
    Wave,
    /// マルチメディアの時計のスレッドの続き (次の手続きか待ち)。
    Timer,
    /// CreateWindowExA の続き。
    Create {
        /// 作っているウィンドウ。
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        step: CreateStep,
    },
    /// WindowFromPoint の送った WM_NCHITTEST の答え ([`crate::win::user32::frompoint`])。
    FromPoint {
        /// 尋ねたウィンドウ。
        hwnd: Hwnd,
        /// 画面の点。
        pt: crate::win::user32::Point,
    },
    /// クリップボードの関数の続き ([`crate::win::user32::clipboard`])。
    Clipboard(Box<crate::win::user32::clipboard::ClipStep>),
    /// SetErrorInfo・GetErrorInfo が情報の関数を呼んだ続き ([`crate::win::oleaut32::errinfo::returned`])。
    ErrorInfo(crate::win::oleaut32::errinfo::Step),
    /// VARIANT と SAFEARRAY の関数が、持っているオブジェクトの AddRef・Release を呼んだ続き ([`crate::win::oleaut32::work::run`])。
    Automation(Box<crate::win::oleaut32::work::Errand>),
    /// EnumWindows の次のウィンドウ ([`crate::win::user32::enumerate`])。
    Enumerate,
    /// acmDriverEnum の続き。
    AcmEnum {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        instance: u32,
        /// 残りの駆動部の HACMDRIVERID と fdwSupport。
        rest: Vec<(u32, u32)>,
    },
    /// アプリが足した音の圧縮の駆動部へ知らせた続き ([`crate::win::msacm32::own::run::returned`])。
    Acm(Box<crate::win::msacm32::own::run::Job>),
    /// DirectSoundEnumerateA の続き。
    DsoundEnum {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
        /// 次に呼ぶ装置の番号。
        next: usize,
    },
    /// IDirect3D7::EnumDevices の続き。
    D3dEnum {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
        /// 次に呼ぶ装置の番号。
        next: usize,
    },
    /// IDirectDraw7::EnumSurfaces の続き。
    DDrawEnumSurfaces {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
        /// 残りの面 (並べたときの番地と作った順の番号。呼び返しの後に照らし直す)。
        rest: Vec<crate::win::ddraw::query::Listed>,
    },
    /// DirectDrawEnumerateExA の最初の装置の続き ([`crate::win::ddraw::drivers`])。
    DDrawAttached {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
    },
    /// IDirectDraw7::EnumDisplayModes の続き。
    DDrawEnumModes {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
        /// 次に調べる番号。
        next: usize,
        /// 渡し方。
        listing: crate::win::ddraw::modes::Listing,
    },
    /// IDirect3DDevice7::EnumTextureFormats の続き。
    D3dEnumFormats {
        /// 呼び返しのアドレス。
        target: u32,
        /// 呼び返しに渡すデータ。
        context: u32,
        /// 次に呼ぶ形式の番号。
        next: usize,
    },
    /// EnumCalendarInfoA・EnumSystemLocalesA・EnumSystemLocalesEx の次の文字列 ([`crate::win::kernel32::text_calls`])。
    Texts {
        /// 呼び返しのアドレス。
        target: u32,
        /// 残りの呼び出しの引数 (文字列は終わりの 0 を含むバイトの中身)。
        rest: Vec<Vec<Arg>>,
    },
    /// シェーダーの検査の、同じ命令の次の報告 ([`crate::win::d3d9`])。
    Reports {
        /// 報告の関数のアドレス。
        target: u32,
        /// 残りの報告の引数。
        rest: Vec<Vec<Arg>>,
        /// 報告し終えたときの関数の結果。
        value: u32,
    },
    /// Direct3D 11 のオブジェクトに付けたゲストのオブジェクトの、次の AddRef か Release ([`crate::win::dxgi::private`])。
    Visits(crate::win::dxgi::private::Visits),
    /// EnumFontFamiliesExA の次の書体 ([`crate::win::gdi32::text::fontlist`])。
    Fonts,
    /// ImageList_Read が IStream::Read を呼んだ続き ([`crate::win::comctl32::imagelist::read_returned`])。
    ImageListRead(Box<crate::win::comctl32::imagelist::Reading>),
    /// IWICPalette_GetColorCount_Proxy が GetColorCount を呼んだ続き ([`crate::win::windowscodecs::proxies::counted`])。
    PaletteCount {
        /// 色の数の出力先。
        out: u32,
    },
    /// DestroyPropertySheetPage が PSPCB_RELEASE を知らせた続き ([`crate::win::comctl32::sheet::released`])。値はページ。
    SheetPage(u32),
    /// mmio の関数が、呼び手の手続きか kernel32 の関数を呼んだ続き ([`crate::win::winmm::mmio::run::returned`])。
    Mmio(Box<crate::win::winmm::mmio::run::Job>),
    /// d3dcompiler_47 の関数が、呼び手の手続きか kernel32 の関数を呼んだ続き ([`crate::win::d3dcompiler::task::returned`])。
    Shader(crate::win::d3dcompiler::task::Task),
    /// 平らなスクロールバーの手続きが WM_NCCALCSIZE を元の手続きへ渡した続き ([`crate::win::comctl32::flat::size_returned`])。
    FlatSize(crate::win::comctl32::flat::Sizing),
    /// 順に送るメッセージの列の続き ([`crate::win::user32::seq`])。
    Sequence,
    /// メッセージの取り出しの続き (WM_NCHITTEST・WM_SETCURSOR の戻り)。
    Retrieve(crate::win::user32::retrieve::Retrieve),
    /// DLL の初期化の関数と TLS の関数 ([`Windows::notices`]) の、`next` 番目からを呼ぶ。
    Notify {
        /// 関数に渡す理由。
        reason: crate::win::TlsReason,
        /// 次に呼ぶ関数の番号。
        next: u32,
        /// 呼び終えた後。
        after: After,
    },
    /// 実行中に読み込むか放すゲストの DLL の DllMain の戻り ([`crate::win::kernel32::dynamic`])。
    Library,
    /// FLS の後始末の関数を順に呼ぶ ([`crate::win::kernel32::fls`])。
    Fls {
        /// 残りの関数と値。
        pending: Vec<FlsCleanup>,
        /// 呼び終えた後。
        done: FlsDone,
    },
    /// DialogBoxParamA の続き ([`crate::win::user32::dialog::step`])。
    Dialog {
        /// 作っているダイアログ。
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        step: crate::win::user32::dialog::DialogStep,
    },
    /// DefDlgProcA がダイアログの手続きを呼んだ続き ([`crate::win::user32::dialog::def_dlg_returned`])。
    DefDlg {
        /// ダイアログ。
        hwnd: Hwnd,
        /// メッセージ。
        message: u32,
        /// 引数。
        wparam: u32,
        /// 引数。
        lparam: u32,
    },
    /// DestroyWindow の続き。
    Destroy {
        /// 壊しているウィンドウ。
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        step: DestroyStep,
        /// 壊し終えたときの関数の結果 (DestroyWindow は TRUE、WM_CLOSE の既定の処理は 0)。
        done: u32,
    },
}

/// 続き一つの大きさの上限 (バイト)。手続きを呼ぶたびに続きを一つ積むので、一つの腕の欄が増えると全ての呼び出しの確保が増える
/// (画面のモードの並べ方の 56 バイトが最も大きい)。これより大きい続きは箱に入れる。
const THEN_BYTES: usize = 56;
const _: () = assert!(core::mem::size_of::<Then>() <= THEN_BYTES, "手続きが戻った後の続きが大きすぎる (大きい腕を箱に入れる)");

/// FLS の後始末の関数の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlsCleanup {
    /// 後始末の関数 (`FlsAlloc` に渡したもの)。
    pub function: u32,
    /// 渡す値 (スレッドがその番号に置いた 0 でない値)。
    pub value: u32,
}

/// FLS の後始末を呼び終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlsDone {
    /// 関数 (`FlsFree`) の結果としてこの値を返す。
    Return(u32),
    /// 眠っているファイバー (記録の番地) を消す続き (`DeleteFiber`)。
    Fiber(u32),
    /// スレッドかプロセスの終わりの続き。
    End(Ending),
}

/// スレッドかプロセスの終わり (FLS の後始末の後に DLL へ知らせて終える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// DLL_THREAD_DETACH を知らせてスレッドをこの終了コードで終える。
    Thread(u32),
    /// DLL_PROCESS_DETACH を知らせてプロセスをこの終了コードで終える。
    Process(u32),
}

/// 知らせ終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// スレッドの開始関数 (最初のスレッドなら実行ファイルの入口) へ移る。
    Start,
    /// スレッド (DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) をこの終了コードで終わらせる。
    Exit(u32),
}

/// CreateWindowExA が送るメッセージ (送る順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateStep {
    /// WM_GETMINMAXINFO (重なるウィンドウだけ。WM_NCCREATE の前に送る)。
    MinMax,
    /// WM_NCCREATE。
    NcCreate,
    /// WM_NCCALCSIZE。
    NcCalcSize,
    /// WM_CREATE。
    Create,
    /// WM_SIZE。
    Size,
    /// WM_MOVE。
    Move,
}

/// DestroyWindow が送るメッセージ (送る順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestroyStep {
    /// 持ち主を壊すときの WM_RENDERALLFORMATS (クリップボード)。
    Render,
    /// クリップボードの持ち主でなくなった。
    Disowned,
    /// 子孫 (親が先の順の `0` 番目) の WM_RENDERALLFORMATS。
    ChildRender(u32),
    /// 子孫 (親が先の順の `0` 番目) がクリップボードの持ち主でなくなった。
    ChildDisowned(u32),
    /// 0x0090 (WM_UAHDESTROYWINDOW。Windows 実機は WM_DESTROY の前に送る)。
    UahDestroy,
    /// WM_DESTROY。
    Destroy,
    /// WM_NCDESTROY。
    NcDestroy,
    /// 子孫 (親が先の順の `0` 番目) の WM_DESTROY。
    ChildDestroy(u32),
    /// 子を持たない最初の子孫の WM_NCDESTROY。
    ChildNcDestroy,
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

impl Then {
    /// ゲストの関数を呼ぶ前に、入口の ESP の下で 0 に消す所 (ESP からの下への距離の、遠い端と近い端)。
    ///
    /// EnumDisplayModes の呼び返しだけが持つ: Windows 実機 (808 の guest/ddstack.c、2026-12-22) の ddraw は、モードを読む大きな構造を
    /// スタックで消してから呼び返すので、入口の下の 0x30 から 0xD4 に 0 が残る。体験版 4025 の呼び返しは、そこに置いた DEVMODEA の
    /// dmSize を書かずに ChangeDisplaySettingsA へ渡す。
    ///
    /// # 契約
    /// - 拒む: EnumDisplayModes の呼び返しでなければ `None`
    /// - 後: 遠い端 0xD4 と近い端 0x2C @test(sake::guests ddstack::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<(u32{v: v == 0xD4}, u32{v: v == 0x2C})>)]
    const fn cleared(&self) -> Option<(u32, u32)> {
        if matches!(self, Self::DDrawEnumModes { .. }) { Some((0xD4, 0x2C)) } else { None }
    }
}

/// 呼び出し中の手続きの記録。
#[derive(Clone, Debug)]
pub(super) struct Saved {
    then: Then,
    /// 元の関数から戻るときの枠。
    frame: Frame,
    /// 積む前の ESP。
    esp: u32,
    /// [`Arg::Block`] を置いたアドレスと長さ (引数の順)。
    blocks: Vec<(Va, usize)>,
}

/// 4 バイトの境へ切り上げた長さ。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `len` を 4 の倍数へ切り上げた長さ
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(usize) -> Option<u32>)]
fn padded(len: usize) -> Option<u32> {
    u32::try_from(len).ok()?.checked_add(3).map(|len| len & !3)
}

/// ゲストの関数を呼ぶ枠をスタックへ書く: 引数の中身を置き、`entry` に戻り先、その上に値を順に書く。
/// (閉包の中で `?` を続けて書くと Flux が止まるので、名前のある関数にする。)
///
/// # 契約
/// - 拒む: 書けない番地があれば、その fault
/// - 後: 引数の中身を置き、`entry` に戻り先 `return_gate`、その上の 4 バイトごとに `values` を順に書いた
/// - 変える: mem
/// - 失敗: 変えうる mem — 前の部分を書いた後で止まる (呼ぶ側はアクセス違反を上げる)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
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
    ///
    /// # 契約
    /// - 前: `thread` はゲストの関数から境界へ入ったスレッド @caller
    /// - 拒む: スレッドの状態が無い、または戻す・例外を上げる・ゲストを呼ぶことができなければ `End`
    /// - 後: 戻り値なら枠 `frame` で戻す。待つなら待ちを覚える。例外なら上げる。呼び出しならゲストの関数を呼ぶ
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 戻す途中や呼ぶ途中で止まる
    pub(super) fn reply(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, reply: Reply) -> Result<(), End> {
        match reply {
            Reply::Return(value) => self.resume(env, thread, frame, value),
            Reply::Return64(value) => self.resume64(env, thread, frame, value),
            Reply::ReturnSingle(bits) => self.resume_single(env, thread, frame, bits),
            Reply::Block(pending) => {
                if pending.leaves_port() && !self.kernel32.ports.idle() {
                    super::kernel32::ports::blocks(&mut self.kernel32, self.core.process, env, thread)?;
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
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、引数が大きすぎる、またはスレッドを続けられなければ `End`
    /// - 後: 枠の分だけ下げてから、引数の中身と値と戻り先 (CALLBACK_RETURN) をスタックへ積み、[`Then::cleared`] の所を 0 で消し、戻ったときの続きを覚えてゲストの関数へ移る。スタックへ書けなければ access violation を上げる
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    /// - 順序: スタックへ積んでから、続きを覚えてスレッドを続ける
    fn call_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, callback: Callback) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let mut top = Va::new(esp);
        let mut blocks = Vec::new();
        let mut values = Vec::new();
        for arg in &callback.args {
            match arg {
                Arg::Value(value) => values.push(*value),
                Arg::Frame(bytes) => top = top.wrapping_add(bytes.wrapping_neg()),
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
                Arg::Value(_) | Arg::Frame(_) => continue,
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
        let return_gate = GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(u32::try_from(CALLBACK_RETURN).unwrap_or(0)));
        let count = u32::try_from(values.len()).map_err(|_| state("引数の数"))?;
        let entry = top.wrapping_add(count.wrapping_add(1).wrapping_mul(4).wrapping_neg());
        if let Some((far, near)) = callback.then.cleared() {
            let len = usize::try_from(far.saturating_sub(near)).map_err(|_| state("消す所の長さ"))?;
            placed.push((entry.wrapping_add(far.wrapping_neg()), vec![0; len]));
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
    ///
    /// # 契約
    /// - 拒む: スレッドの状態が無い、続きを扱えない、または戻せなければ `End`
    /// - 後: 呼んでいなければ access violation。呼んでいれば戻り値と、渡した中身を読み戻した値で続きを扱って元の関数へ戻る。中身を読めなければ access violation
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 続きを取り出してスタックを戻した後で止まる
    pub(super) fn callback_returned(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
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
        let reply = user32::api::then(self, env, thread, saved.then, result, &contents)?;
        self.reply(env, thread, saved.frame, reply)
    }
}
