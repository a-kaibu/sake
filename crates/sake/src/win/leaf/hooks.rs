//! DLL が土台に差し込む、受け口の表。

use super::*;

/// CoCreateInstance の作り手の関数: 呼んだ位置と API の名前と IID から、新しい物の `iid` のポインタを作る。物が答えない IID なら `None` (物は残らない)。
type Make = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, &'static str, [u8; 16]) -> Result<Option<u32>, End>;

/// CoCreateInstance の作り手。関数を、切れ端への参照と同じ構造体 ([`Class`]) に直に置くと Flux が止まるので、包む。
#[derive(Clone, Copy, Debug)]
pub struct Maker(pub Make);

/// 葉の DLL がサーバのクラス。
#[derive(Debug)]
pub struct Class {
    /// クラスを指す CLSID の全て。
    pub ids: &'static [[u8; 16]],
    /// サーバの DLL を載せる動作。
    pub deed: Deed,
    /// 外側のオブジェクトを渡したときの扱い。
    pub aggregation: Aggregation,
    /// 作り手。
    pub make: Maker,
}

/// クラスの集約の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregation {
    /// CLASS_E_NOAGGREGATION で断る。
    Refused,
    /// 外側を見ずに、集約しない物を作る。
    Ignored,
    /// 測っていない。
    Unmeasured,
}

/// 裏のスレッドの一回分。自分のスレッドでなければ `None`。
type Serve = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), ThreadId) -> Result<Option<Reply>, End>;

/// 終わったスレッドの物を返す。
type ThreadEnded = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), ThreadId) -> Result<(), End>;

/// 音の出力装置ごとの、止まった回数。
type Starved = fn(&mut Loans<'_>, ProcessId) -> Vec<(u32, u64)>;

/// 解け方を受けて、止めた関数の処理を続ける。
type Woken = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, WaitOutcome) -> Result<Reply, End>;

/// [`super::Pending::Leaf`] で止めたスレッドの続き。
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// 待ちが解けた。関数の処理を続ける。
    pub woken: Woken,
    /// 待っていたスレッドが終わった待ちを忘れる。
    pub forget: fn(&mut Loans<'_>, &mut Windows, ThreadId) -> Result<(), End>,
}

/// 終わるプロセスの、葉の DLL の片付けの後の続き: DLL への次の知らせと、終了コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Departure {
    /// 次の知らせの番号。
    next: u32,
    /// プロセスの終了コード。
    code: u32,
}

impl Departure {
    /// `next` 番目の知らせから続け、`code` で終わる。
    pub(in crate::win) const fn new(next: u32, code: u32) -> Self {
        Departure { next, code }
    }

    /// 片付けを終えたので、残りの知らせを続けて、プロセスを終える。
    ///
    /// # 契約
    /// - 拒む: 知らせる関数を読めないか、プロセスを終えられなければ `End`
    /// - 後: 次の知らせから続ける @test(sake::guests acmuser::the_default_host_matches_windows)
    pub fn resume<D: DllState>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        let thread = ctx.thread();
        let (win, env) = ctx.whole();
        win.notify_on(env, thread, (TlsReason::ProcessDetach, self.next, After::Exit(self.code)))
    }
}

/// 終わるプロセスの片付けを始める関数。
type Leave = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, Departure) -> Result<Reply, End>;

/// 終わるプロセスで、ゲストの手続きを呼んで片付ける葉の DLL の関数。
#[derive(Clone, Copy, Debug)]
pub struct Departing {
    /// 片付けるものが残っているか。
    pub keeps: fn(&mut Loans<'_>, ProcessId) -> Result<bool, End>,
    /// 片付けを始める。終えたら [`Departure::resume`] で続ける (そのとき、片付けるものは残っていない)。
    pub leave: Leave,
}

/// kernel32 の、待ちか読み書きか手続きが終わった後の続き。待ちを起こした関数と同じ crate にある。
#[derive(Clone, Copy, Debug)]
pub struct Kernel32Steps {
    /// kernel32 の関数の待ちが解けた。
    pub waited: fn(&mut Ctx<'_, '_, Kernel32>, Pending, WaitOutcome) -> Result<Reply, End>,
    /// ファイル全体の読み込みが終わった。待っていた関数の答えを決める。
    pub read: fn(&mut Ctx<'_, '_, Kernel32>, Whole, Finished<'_>) -> Result<Answered, End>,
    /// ファイル全体の読み込みの待ちが解けた。まだすることがあれば、その答え。
    pub reread: fn(&mut Ctx<'_, '_, Kernel32>, Whole, IoId) -> Result<Option<Reply>, End>,
    /// 待たせずに出した読み書きが終わった。
    pub overlapped: fn(&mut Ctx<'_, '_, Kernel32>, IoId, IoOutcome, &[u8]) -> Result<(), End>,
    /// 積まれた手続きが戻った。
    pub delivered: fn(&mut Ctx<'_, '_, Kernel32>, Delivered) -> Result<Reply, End>,
    /// CopyFileEx の進み具合の手続きが戻った。
    pub copied: fn(&mut Ctx<'_, '_, Kernel32>, Job, u32) -> Result<Reply, End>,
}

/// 本体の出来事を受ける、葉の DLL の関数。受けないものは `None`。
#[derive(Debug)]
pub struct Hooks {
    /// プロセスの最後の CoUninitialize の後。
    pub apartments_ended: Option<fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At) -> Result<(), End>>,
    /// 音の裏のスレッドが、始まるか待ちが解けた ([`Windows::wave_service_gate`] から始めたスレッド)。
    pub serve: Option<Serve>,
    /// 動いているプロセスのスレッドが終わった。
    pub thread_ended: Option<ThreadEnded>,
    /// プロセスが自分 (表の DLL) を放した。読み込んでいる間だけ続く状態を捨てる。
    pub unloaded: Option<fn(&mut Loans<'_>, ProcessId) -> Result<(), End>>,
    /// 開いている音の出力装置ごとの、止まった回数 (装置のハンドル、回数)。
    pub starved: Option<Starved>,
    /// 実行かプロセスが終わるので、ホストの資源を返す。
    pub release_host: Option<fn(&mut Loans<'_>, ProcessId, &mut Env<'_>)>,
    /// 止めたスレッドの続き。
    pub waits: Option<Waits>,
    /// 終わるプロセスの片付け (ゲストの DLL への知らせの後)。
    pub departing: Option<Departing>,
    /// ole32 の呼んだオブジェクトの関数の戻り。
    pub ole: Option<OleSteps>,
    /// kernel32 の続き。
    pub kernel32: Option<Kernel32Steps>,
}

impl Hooks {
    /// 何も受けない。
    pub const NONE: Hooks = Hooks { apartments_ended: None, serve: None, thread_ended: None, unloaded: None, starved: None, release_host: None, waits: None, departing: None, ole: None, kernel32: None };
}
