//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の障害を一つの値へ潰さない。

use sake_core::end::Broken;
use sake_core::host::StorageError;
use sake_macho::Refusal;
use sake_num::{Absent, OrAbsent as _};
use sake_process::abort::Abort;

/// プロセスを終わらせるシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// 不正な命令 (SIGILL)。
    IllegalInstruction,
    /// ブレークポイントか単一ステップ (SIGTRAP)。
    Trap,
    /// プロセスが自分を終わらせた (SIGABRT)。
    Abort,
    /// 計算の例外 (SIGFPE)。
    FloatingPoint,
    /// 始められなかった (SIGKILL)。
    Kill,
    /// 番地はあるが、許されていない (SIGBUS)。
    Bus,
    /// 何も無い番地か、許されない命令 (SIGSEGV)。
    Segmentation,
    /// 読み手の閉じた出力へ書いた (SIGPIPE)。動作を替える呼び出し (sigaction など) は扱わずに止めるので、既定の「終わる」になる。
    Pipe,
}

impl Signal {
    /// macOS での番号。
    ///
    /// # 契約
    /// - 後: 番号 @test(every_file_ends_as_on_macos)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: 0 < v && v < 32})]
    pub const fn number(self) -> u8 {
        match self {
            Signal::IllegalInstruction => 4,
            Signal::Trap => 5,
            Signal::Abort => 6,
            Signal::FloatingPoint => 8,
            Signal::Kill => 9,
            Signal::Bus => 10,
            Signal::Pipe => 13,
            Signal::Segmentation => 11,
        }
    }
}

/// 答えを本物で確かめていない、システムコールの使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// ファイルの層が確かめていない使い方。
    Files(sake_files::Case),
    /// 触れられない番地の引数。
    Address,
    /// 知らない旗。
    Flags,
    /// 知らない命令 (fcntl)。
    Command,
    /// 自分へ SIGABRT を送る他の kill。
    Signal,
    /// 引数で番号を渡す形 (syscall) の、レジスタに入らない六つめの引数。
    SixthArgument,
    /// 使えない最初の番地 (page zero) への操作。
    PageZero,
    /// 4 GiB より下の番地の対応づけ。
    LowAddress,
    /// ページにコードの署名を付ける権限の旗。
    Signing,
    /// 実行ファイルとスタックの、ファイルの決めた上限に依る権限の変更。
    MaximumProtection,
    /// stdio の関数の、扱わない書式の指定や長さ。
    Format,
    /// `stdout`・`stderr` でない `FILE *`。
    Stream,
    /// 標準出力がパイプでない、溜める長さ以上の書式、途中で書けないなど、確かめていない stdio の形。
    Buffering,
    /// 確かめていない確保の使い方 (4 GiB を超える長さ、塊の始まりでない番地の `realloc`)。
    Heap,
    /// 確かめていないソケットの使い方 (扱わない家族・旗・長さ・設定)。
    Socket,
    /// 確かめていない `poll`・`select` の形 (限りない待ち、例外の組など)。
    Poll,
    /// 確かめていない `qsort` の形 (大きすぎる要素や個数)。
    Sort,
}

/// 記録に残す名前の、長い方を切った写し。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    bytes: [u8; 96],
    length: usize,
}

impl Name {
    /// `name` の写し。
    ///
    /// # 契約
    /// - 後: 先頭の 96 バイトまで @test(a_missing_name_is_reported)
    ///
    /// 篩型で絞らない: どの長さの名前でも (長ければ切る)
    #[must_use]
    pub fn new(name: &[u8]) -> Name {
        let mut bytes = [0; 96];
        for (to, from) in bytes.iter_mut().zip(name) {
            *to = *from;
        }
        Name { bytes, length: name.len().min(96) }
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{:?}", String::from_utf8_lossy(self.bytes.get(..self.length).absent_default(Absent::PastEnd)))
    }
}

/// 動的リンクで扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linkage {
    /// 表が読めない形。
    Table(sake_macho::Unlinkable),
    /// libSystem でないライブラリ。
    Library(Name),
    /// 自前の libSystem に無い名前。
    Symbol(Name),
    /// ライブラリでない所から探す名前。
    Source(Name),
    /// ファイルがスタックの大きさを決めている。
    StackSize,
    /// 自前の libSystem を置く番地を、実行ファイルが使っている。
    Occupied,
    /// 番地を書く所が書けない。
    Unwritable,
}

/// このランタイムの対応範囲に無いもの。ゲストの誤りではない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// 参照実行器が扱わない命令。
    Instruction(sake_x64::exec::Unsupported),
    /// 実装していないシステムコール。値は RAX の下の 32 ビット (種類と番号)。
    Call(u32),
    /// システムコールの番号と、確かめていない使い方。
    Use(u32, Case),
    /// 利用者の割り込みの口 (0x80 から 0x83)。
    Interrupt(u8),
    /// `LC_UNIXTHREAD` で始まるのに動的リンカを先に始める実行ファイル。
    Linker,
    /// 動的リンクの、自前の動的リンカが扱わないもの。
    Linking(Linkage),
    /// スタックの場所に範囲を持つ実行ファイル。
    StackTaken,
    /// Objective-C の使い方で、自前のランタイムが扱わないもの。
    Messaging(Messaging),
}

/// 自前の Objective-C のランタイムが扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Messaging {
    /// クラスの表が読めない形。
    Table(sake_macho::Unreadable),
    /// クラスの表が登録できない。
    Classes(sake_mac_core::objc::Unloadable),
    /// 始める前に `+load` を呼ぶクラス。
    Load,
    /// 来ることの無いイベントを待つ `run`。
    Events,
    /// 自前のフレームワークに無いメソッド。
    Framework(Name),
    /// 文字列の外の番号と、文字列でない引数 (macOS は例外で終わる)。
    Argument,
    /// クラスでもオブジェクトでもない受け手。
    Receiver,
}

/// 実行の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// プロセスが自分で終わった。値は親から見える終了コード。
    Exited(u8),
    /// シグナルで終わった。
    Signaled(Signal),
    /// 実行ファイルを始められない。
    Refused(Refusal),
    /// 引数と環境が大きすぎる (E2BIG)。
    ArgumentsTooLong,
    /// 対応範囲に無いものに当たった。
    Unsupported(Unsupported),
    /// ゲストの結果でない理由 (実行量や資源の上限、ホストの指示、ランタイム内部の障害) で止まった。
    Aborted(Abort),
    /// ホストが、ゲストの結果へ対応づけられない失敗を返した。
    Host(StorageError),
}

impl From<Abort> for End {
    fn from(abort: Abort) -> End {
        End::Aborted(abort)
    }
}

/// 実行の後の片付けと外との通信を運ぶ呼ぶ側の、ファイルの層の失敗。どれも内部の状態の誤りで実行を止める。
impl From<sake_files::Failure> for End {
    fn from(failure: sake_files::Failure) -> End {
        match failure {
            sake_files::Failure::Broken(what) => state(what),
            sake_files::Failure::Refused(_) | sake_files::Failure::Unmeasured(_) | sake_files::Failure::Unnamed(_) => state("外との通信を運べない"),
        }
    }
}

/// 内部の状態の誤り `what` で実行を止める `End`。
pub(crate) const fn state(what: &'static str) -> End {
    End::Aborted(fault(what))
}

pub(crate) const fn fault(what: &'static str) -> Abort {
    Abort::Broken(Broken::State(what))
}
