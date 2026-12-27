//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の
//! 障害を一つの値へ潰さない。

use sake_save::Save;
use kome::Resource;

pub use sake_core::end::Broken;
use sake_host::StorageError;

/// ゲストの中で起きた、処理されなかった例外。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Exception {
    /// 例外の番号 (NTSTATUS)。
    #[save(1)]
    pub code: u32,
    /// 例外が起きた命令のアドレス。
    #[save(2)]
    pub eip: u32,
    /// 例外の記録の引数に載る中身。
    #[save(3)]
    pub detail: Detail,
}

/// 例外の記録の引数に載る中身 (例外の種類ごとに決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Detail {
    /// 引数で表す中身が無い。
    #[save(1)]
    Plain,
    /// アクセス違反の、触れようとしたアドレスと触れ方 (引数の二つ)。整列していない 16 バイトの読み書きと
    /// MXCSR の予約のビットへの書き込み (#GP) は、アドレス 0xFFFFFFFF の読み (guest/sse.golden)。
    #[save(2)]
    Access(#[save(1)] Violation),
    /// SSE の例外 (#XM) の、例外の時の MXCSR (引数の二つ: 0 と MXCSR、guest/sse.golden)。
    #[save(3)]
    Simd {
        /// 例外の時の MXCSR (起きた例外のフラグを立てた値)。
        #[save(1)]
        mxcsr: u32,
    },
}

/// アクセス違反の中身 (例外の記録の引数の二つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Violation {
    /// 触れようとしたアドレス。
    #[save(1)]
    pub addr: u32,
    /// 触れ方。
    #[save(2)]
    pub access: Touch,
}

/// アクセス違反の触れ方 (例外の記録の最初の引数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Touch {
    /// 読み。
    #[save(1)]
    Read,
    /// 書き。
    #[save(2)]
    Write,
    /// 命令の読み (実行)。
    #[save(3)]
    Execute,
}

/// このランタイムの対応範囲に無いもの。ゲストの誤りではない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// 参照実行器が扱わない命令。
    Instruction {
        /// 命令のアドレス。
        eip: u32,
        /// 命令の先頭から読めたバイト列。
        bytes: Vec<u8>,
    },
    /// セグメントレジスタへの MOV (記述子の表を扱わない)。
    Segment {
        /// 命令のアドレス。
        eip: u32,
        /// 読み込もうとしたセレクタ。
        selector: u16,
    },
    /// 実装していない関数が呼ばれた。
    Import {
        /// モジュールの名前。
        module: String,
        /// 関数の名前、または序数。
        symbol: String,
    },
    /// 実装している関数の、扱わない使い方。
    Api {
        /// 関数の名前。
        api: &'static str,
        /// 扱わない使い方。
        case: sake_core::end::Case,
    },
    /// 扱わない形の実行ファイル。
    Image(sake_pe::Feature),
    /// x64 の呼び出しの引数か答えを、32 ビットの関数との間で写せない。
    Wide {
        /// 関数の名前。
        api: &'static str,
        /// 写せない理由。
        lost: sake_win64::types::Lost,
    },
    /// x64 のプログラムの例外。32 ビットの連なりのどのハンドラも受けなかった。
    WideException(Exception),
    /// x64 のプログラムが 4 GiB から先の番地に触れた (sake はそこに何も置かないので、Windows ではアクセス違反)。
    WideAddress {
        /// 命令の番地。
        rip: u64,
        /// 触れた番地。
        addr: u64,
    },
    /// 入口の無い実行ファイル。
    NoEntry,
    /// 再配置の情報が無く、望む基底へ置けない実行ファイル。
    FixedBase(u64),
    /// 境界の入口の数を超える import。
    TooManyImports,
    /// カーネルと共有する読み出し専用の領域へのアクセス。
    SharedUserData(Exception),
    /// ソフトウェア割り込み。
    Interrupt(u8),
    /// TLS の関数の表が [`crate::win::MAX_TLS_CALLBACKS`] 個を超えても終わらない。
    TlsCallbacks,
    /// DLL が互いに import しあう (読み込みの順が決まらない)。値は輪の中の DLL。
    ImportCycle(String),
    /// DLL に無い export の import。Windows もプロセスを始めない (STATUS_ENTRYPOINT_NOT_FOUND)。
    MissingExport {
        /// DLL の名前。
        module: String,
        /// 関数の名前、または序数。
        symbol: String,
    },
    /// スレッドごとの記憶域 (TLS) のディレクトリを持つ DLL。
    DllTls(String),
    /// DLL の初期化の関数がプロセスの初めに FALSE を返した。
    DllInit(String),
    /// まだ読み込んでいない、実行ファイルと同じ所の DLL への export の転送。値は転送先。
    Forward(String),
    /// 読めない (目録・名前表・cmap・埋め込みビットマップの無い) 機械のフォントのファイル。値はファイルの名前。
    MachineFont(String),
}

impl Unsupported {
    /// 番地 `eip` の、初めの `len` バイトが読めた扱わない命令。
    ///
    /// # 契約
    /// - 後: `bytes` の初めの `len` バイト (`len` が長さを超えれば全体) を持つ [`Unsupported::Instruction`] @test(sake::win64 an_unknown_instruction_is_named)
    #[must_use]
    pub fn instruction(eip: u32, bytes: &[u8], len: u8) -> Self {
        Self::Instruction { eip, bytes: bytes.iter().copied().take(usize::from(len)).collect() }
    }
}

/// 実行の終わり方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// プロセスが終了した。
    Exited {
        /// 終了コード。
        code: u32,
        /// 処理されなかった例外で終わったなら、その例外。
        exception: Option<Exception>,
    },
    /// 対応範囲に無いものに当たった。
    Unsupported(Unsupported),
    /// 実行ファイルが壊れている。
    BadImage(sake_pe::PeError),
    /// 実行できるスレッドも、待っている出来事も無い。
    Hung,
    /// 実行量の上限に達した。
    StepLimit,
    /// ホストが実行を止めた ([`crate::host::Control::halted`])。
    Halted,
    /// 接続した側が実行を止めた ([`crate::session::Session::cancel`])。
    Cancelled,
    /// ゲストの結果へ対応づけていない場所で、資源の上限に達した。
    Limit(Resource),
    /// ホストが、ゲストの結果へ対応づけられない失敗を返した。
    Host(StorageError),
    /// ランタイム内部の障害。
    Broken(Broken),
}

impl End {
    /// 自分で終わらずに止まったなら、その訳 (報告に書く形)。
    ///
    /// # 契約
    /// - 後: プロセスが終了したときだけ `None` @test(sake-prof the_report_tells_only_a_stopped_run)
    #[must_use]
    pub const fn stopped(&self) -> Option<&dyn std::fmt::Debug> {
        match self {
            End::Exited { .. } => None,
            End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Limit(_) | End::Host(_) | End::Broken(_) => Some(self),
        }
    }
}

impl From<kome::Error> for End {
    fn from(error: kome::Error) -> End {
        match error {
            kome::Error::Exhausted(resource) => End::Limit(resource),
            kome::Error::Stale(_) | kome::Error::Refused(_) | kome::Error::Foreign | kome::Error::Broken(_) => {
                End::Broken(Broken::Kernel(error))
            }
        }
    }
}

/// kome の結果を、資源の上限 (ゲストへ返せる) と、それ以外の失敗 (実行を止める) に分ける。
///
/// # 契約
/// - 拒む: 資源の上限でない kome の失敗なら `Err(End)` (実行を止める)
/// - 後: 成功なら `Ok(Ok(値))`、資源の上限なら `Ok(Err(資源))` (ゲストへ返せる) @test(a_thread_limit_leaves_the_guest_waiting_for_nobody)
/// - 失敗: 何も変えない @test(an_unmappable_host_failure_stops_the_run)
pub fn or_limit<T>(result: Result<T, kome::Error>) -> Result<Result<T, Resource>, End> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(kome::Error::Exhausted(resource)) => Ok(Err(resource)),
        Err(error) => Err(End::from(error)),
    }
}

#[cfg(test)]
mod tests {
    use kome::{Error, Resource};
    use proptest::prelude::*;

    use super::{Broken, End, or_limit};

    proptest! {
        /// 上限に届いた誤りだけが、呼び手が選べる答えになる。ほかの誤りは実行の終わり。
        #[test]
        fn only_a_reached_limit_is_an_answer(value in any::<u32>(), resource in prop::sample::select(vec![Resource::Processes, Resource::Threads, Resource::Objects, Resource::Timers])) {
            prop_assert_eq!(or_limit(Ok(value)), Ok(Ok(value)));
            prop_assert_eq!(or_limit::<u32>(Err(Error::Exhausted(resource))), Ok(Err(resource)));
            prop_assert_eq!(or_limit::<u32>(Err(Error::Foreign)), Err(End::Broken(Broken::Kernel(Error::Foreign))));
        }

        /// 途中で止まった実行だけが、止まった理由を言う。
        #[test]
        fn only_an_unfinished_run_says_why(code in any::<u32>(), at in 0usize..5) {
            let exited = End::Exited { code, exception: None };
            prop_assert!(exited.stopped().is_none());
            let ends = [End::Hung, End::StepLimit, End::Halted, End::Cancelled, End::Limit(Resource::Threads)];
            let end = &ends[at];
            prop_assert_eq!(end.stopped().map(|reason| format!("{reason:?}")), Some(format!("{end:?}")));
        }
    }
}
