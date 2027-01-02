//! システムコールの答えと、実行の側へ渡す頼み。

use sake_linux_core::capability::Version;
use sake_linux_core::groups::Recipient;
use sake_linux_core::uring::Direction;

use super::*;

/// システムコールを処理した結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 引数を断る `waitid`。断っても `at` の `siginfo` には 0 を書く。
    Refusing {
        /// 理由。
        errno: Errno,
        /// `siginfo` の番地。
        at: u64,
    },
    /// 順番と CPU の呼び出しを、全てのプロセスを持つ側が行う。
    Schedule(SchedulerCall),
    /// 指すスレッドの権限を `data` へ書く。
    Capabilities {
        /// 相手のスレッドの番号。
        thread: u32,
        /// 頼まれた版。
        version: Version,
        /// 書き先の番地。
        data: u64,
    },
    /// 同じプロセスの他のスレッドの名前を変えてから、答えを戻す。
    Renamed {
        /// 名前を変えるスレッドと、新しい名前。
        renaming: Renaming,
        /// 戻す答え。
        value: u64,
    },
    /// 答えをレジスタへ戻して続ける。失敗なら errno の負の数。
    Answer(u64),
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// 呼んだスレッドが終わる。値は終了コード。
    Left(u8),
    /// 捕まえられないシグナルで終わる。
    Killed(Signal),
    /// 実行するファイルを入れ替えて、始めから続ける。
    Execute(Box<Loaded>),
    /// プロセスを写す。
    Spawn(Spawn),
    /// 子の終わりを受け取る。
    Await(Await),
    /// プロセスへシグナルを送る。
    Send(Sending),
    /// `setns`: 記述子 `fd` の名前空間か、pidfd の指すプロセスの `flags` の名前空間に入る。
    Join {
        /// 名前空間の記述子か pidfd。
        fd: i32,
        /// 種類の旗。
        flags: u32,
    },
    /// 番号 `process` のプロセスを指す記述子を開く。
    OpenProcess {
        /// プロセスの番号 (正)。
        process: u32,
        /// `PIDFD_NONBLOCK`。
        nonblocking: bool,
    },
    /// 濾過を重ねる。同じプロセスの他のスレッドをそろえることがあるので、全てのプロセスを持つ側が行う。
    Confine(Confining),
    /// 通知の記述子を持つ側が、呼んだ側のプロセスの記述子を置く。
    Inject(Injecting),
    /// 他のスレッドを追う呼び出し (ptrace)。
    Trace(Tracing),
    /// 他のプロセスのメモリとの間で写す (process_vm_readv・process_vm_writev)。
    Peer(PeerMemory),
    /// プロセスグループとセッションの呼び出し。
    Jobs(JobCall),
    /// 他のプロセスが進んでから、同じ呼び出しを続ける。
    Block(Waits),
    /// `/proc/<番号>/mem` を読み書きする。
    Remote(RemoteAccess),
    /// `/proc/<番号>` の、プロセスの様子を書いたファイルを読む。
    Told(ToldRead),
    /// 機械全体の様子 (sysinfo) を、番地に書く。全てのプロセスを知る側が答える。
    System(u64),
}

impl Outcome {
    /// 他のスレッドの名前の付け替えがあれば、答えに添える。
    pub(super) fn renaming(self, renamed: Option<Renaming>) -> Outcome {
        match (renamed, self) {
            (Some(renaming), Outcome::Answer(value)) => Outcome::Renamed { renaming, value },
            (Some(_) | None, outcome) => outcome,
        }
    }
}

/// スレッドの名前の付け替え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    /// スレッドの番号。
    pub thread: u32,
    /// 新しい名前。
    pub name: Vec<u8>,
}

/// `/proc` の、内容を OS の層が作るファイルの読み込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToldRead {
    /// 読む記述子。
    pub fd: i32,
    /// 読む中身。
    pub told: Told,
    /// 内容の中の位置。
    pub from: u64,
    /// 書く先。
    pub at: u64,
    /// 頼まれた長さ。
    pub count: u64,
    /// 読んだ長さだけ、記述子の今の位置が進むか (`pread` は進まない)。
    pub advances: bool,
}

/// 他のプロセスのメモリとの間で写す範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerMemory {
    /// 相手のスレッドの番号。
    pub process: u32,
    /// 呼んだプロセスの範囲。
    pub local: Vec<(u64, u64)>,
    /// 相手の範囲。
    pub remote: Vec<(u64, u64)>,
    /// 呼んだプロセスから相手へ写す。
    pub write: bool,
}

/// `ptrace` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracing {
    /// 頼みの番号。
    pub request: u32,
    /// 追われるスレッドの番号。
    pub thread: u32,
    /// 番地の引数。
    pub address: u64,
    /// 値の引数。
    pub data: u64,
}

/// プロセスグループとセッションの呼び出し。番号 0 は、呼んだプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobCall {
    /// グループの番号を答える。
    Group(u32),
    /// セッションの番号を答える。
    Session(u32),
    /// プロセス `process` をグループ `group` に入れる。
    Join {
        /// 入れるプロセス。
        process: u32,
        /// 入れる先のグループ。`None` は呼んだ側の名前空間に無い番号。
        group: Option<u32>,
    },
    /// 新しいセッションを作る。
    Lead,
    /// 端末 `number` の前面のグループを `group` にする。
    Foreground {
        /// 端末の番号。
        number: u32,
        /// グループ。
        group: u32,
    },
    /// 記述子 `fd` の知らせの送り先を `owner` にする。
    Owner {
        /// 記述子。
        fd: i32,
        /// 送り先。番号 0 は持ち主なし。
        owner: sake_files::Aim,
        /// 決める利用者。
        by: u32,
    },
}

/// シグナルを送る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sending {
    /// 宛先 (始めの名前空間の番号。tkill・tgkill はスレッドの番号)。
    pub to: Recipient,
    /// 宛先のスレッドの属するはずのプロセス (tgkill)。
    pub group: Option<u32>,
    /// シグナルの番号 (まだ確かめていない)。0 は、宛先があるかだけを調べる。
    pub signal: u32,
    /// スレッドを指して送るか (tkill・tgkill)。
    pub directed: bool,
}

/// 子を待つ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Await {
    /// 待つ子。
    pub child: Wanted,
    /// 終わり方を書く番地。0 なら書かない。
    pub status_at: u64,
    /// 子の使った資源を書く番地。0 なら書かない。
    pub usage_at: u64,
    /// 終わった子が無ければ、待たずに 0 を答える。
    pub at_once: bool,
    /// 止まった子を知らせる。
    pub stops: bool,
    /// 続いた子を知らせる。
    pub continues: bool,
    /// 終了のシグナルが SIGCHLD でない子だけを待つ (そのような子は作れないので、どの子も当たらない)。
    pub cloned_only: bool,
    /// 受け取るものがまだ無ければ EAGAIN (`PIDFD_NONBLOCK` の pidfd を、待つ頼みで待つ)。
    pub would_block: bool,
    /// `waitid` なら、知らせを書く形。
    pub information: Option<Information>,
}

/// `waitid` の知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Information {
    /// `siginfo` を書く番地。0 なら書かない。
    pub at: u64,
    /// 終わった子を知らせる。
    pub exited: bool,
    /// 知らせた子を残す。
    pub kept: bool,
}

/// `/proc/<番号>/mem` の読み書き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteAccess {
    /// 記述子。
    pub fd: i32,
    /// 呼んだプロセスの側の範囲。
    pub pieces: Vec<Piece>,
    /// 番地。無ければ記述子の今の位置で、読み書きした長さだけ進む。
    pub at: Option<i64>,
    /// 空間から読むか、空間へ書くか。
    pub direction: Direction,
}
