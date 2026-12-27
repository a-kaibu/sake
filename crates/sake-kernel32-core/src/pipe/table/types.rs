//! パイプの表の中身: 端と、つながりと、頼んだ呼び出しと、済んだ後の知らせ先。

use kome::{ObjectId, ProcessId, ThreadId};
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::word::Word;

use crate::ports::Binding;
use crate::sync::EndKey;

use super::super::link::{Link, Side, Work};
use super::super::rights::Rights;

/// つながりの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct LinkKey(u32);

impl LinkKey {
    /// 表の `number` 番目に作ったつながり。
    #[must_use]
    pub const fn new(number: u32) -> LinkKey {
        LinkKey(number)
    }
}

impl LinkKey {
    /// ファイルの番号 (両方の端とその写しは同じ、別のパイプは違う、0 でない値)。
    ///
    /// # 契約
    /// - 後: 識別より 1 大きい値 @kani(pipe_file_numbers)
    #[must_use]
    pub fn number(self) -> u64 {
        u64::from(self.0).saturating_add(1)
    }
}

/// 同じ名前の最初のパイプが決めた作り (名前の無いパイプは一つだけの名前として扱う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Family {
    /// 同じ名前で作ったパイプの集まりの番号。
    pub number: u32,
    /// 書いた区切りを残すか。
    pub message: bool,
    /// 他の計算機からの接続を断るか。
    pub local: bool,
    /// クライアントからサーバーへ流れるか。
    pub inward: bool,
    /// サーバーからクライアントへ流れるか。
    pub outward: bool,
    /// 同時に作れる数。
    pub most: u32,
    /// WaitNamedPipe が時間を渡されないときに待つミリ秒。
    pub patience: u32,
}

/// 呼び出しを頼んで待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asker {
    /// 待っているスレッド。
    pub thread: ThreadId,
    /// スレッドのプロセス。
    pub process: ProcessId,
    /// 待つスレッドを起こす合図 (待ち始めるまでは無い)。
    pub signal: Option<ObjectId>,
    /// 済んだときの端の合図 (OVERLAPPED の要求は持たない)。
    pub after: Option<After>,
    /// 後で結果を書く非同期の要求 (待たせたスレッドは無い)。
    pub later: Option<Later>,
}

/// 開いている端。
#[derive(Clone, Copy, Debug, Save)]
pub struct Open {
    /// 端のつながり。
    pub link: LinkKey,
    /// つながりのどちらの端か。
    pub side: Side,
    /// 開いた権利。
    pub rights: Rights,
    /// 端を指すハンドルの数。
    pub handles: u32,
    /// 位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    pub at: u64,
    /// 端の合図 (名前の無いパイプの端には無い)。
    pub lamp: Option<Lamp>,
    /// 結んだ完了ポート。
    pub bound: Option<Binding>,
    /// SetFileCompletionNotificationModes で消した知らせ。
    pub quiet: Quiet,
}

/// 一つのパイプ。
#[derive(Debug, Save)]
pub struct Pipe<N> {
    /// 中身と待ち。
    pub link: Link,
    /// 名前 (名前の無いパイプは `None`)。
    pub name: Option<N>,
    /// 同じ名前のパイプの仲間。
    pub family: Family,
    /// 作るときに渡した、サーバーの端の書く側と読む側の大きさ。
    pub sizes: [u32; 2],
    /// サーバーの端が開いているか。
    pub served: bool,
    /// 今つながっているクライアントの端。サーバーが切れば外れる。
    pub client: Option<EndKey>,
    /// サーバーの端を作ったプロセスの番号 (外から渡す標準入力と、この欄の無い保存には無い)。
    pub maker: Option<u32>,
    /// 最後につないだクライアントのプロセスの番号。クライアントが閉じても残り、サーバーが切ると消える。
    pub caller: Option<u32>,
}

/// 端の問い合わせの答えを書く所 (0 は書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// GetNamedPipeInfo: 作り・書く側の大きさ・読む側の大きさ・作れる数。
    Info([u32; 4]),
    /// GetNamedPipeHandleState: 読み方と待ち方・開いている数。
    State([u32; 2]),
}

/// 待っているパイプの呼び出しの、答えを書く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Outs {
    /// ReadFile・TransactNamedPipe: バッファと転送量。
    Read {
        /// 読み込む先。
        buffer: Va,
        /// 転送量を書く所 (0 なら書かない)。
        count: Va,
    },
    /// WriteFile: 転送量。
    Write {
        /// 転送量を書く所 (0 なら書かない)。
        count: Va,
    },
    /// 書くものの無い関数 (FlushFileBuffers・ConnectNamedPipe・DisconnectNamedPipe・SetNamedPipeHandleState)。
    Nothing,
    /// PeekNamedPipe: バッファ・見たバイト数・読める数・残りの数 (0 は書かない)。
    Peek([u32; 4]),
    /// 端 `end` の問い合わせ。
    Asked {
        /// 問い合わせた端。
        end: EndKey,
        /// 書く所。
        at: Asked,
    },
}

/// 名前のパイプの端の合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lamp {
    /// kome の合図。
    pub object: ObjectId,
    /// 合図を持つプロセス (端を作ったか開いたプロセス)。
    pub process: ProcessId,
    /// FILE_FLAG_OVERLAPPED の端か。
    pub overlapped: bool,
}

/// 呼び出しが済んだときに端の合図にする値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct After {
    /// 端の合図。
    pub lamp: Lamp,
    /// 成功したときの値 (`None` は変えない)。
    pub value: Option<u32>,
}

/// 後で結果を書く要求。
#[derive(Clone, Copy, Debug, Save)]
pub struct Later {
    /// 要求を頼んだ端。
    pub end: EndKey,
    /// その端のつながり。
    pub link: LinkKey,
    /// OVERLAPPED とイベント。
    pub notice: Notice,
    /// 読み込む先 (読まない要求は 0)。
    pub buffer: Va,
    /// 端の合図。
    pub lamp: Lamp,
    /// 頼んだプログラムの番地の幅。
    pub width: Word,
    /// 済んだら知らせる完了ポート (イベントの下位のビットが立っていれば無し)。
    pub port: Option<Binding>,
    /// 頼んだ時に消えていた知らせ。
    pub quiet: Quiet,
}

/// 済んだ要求の結果を書く所と、シグナルにするイベント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Notice {
    /// Internal と InternalHigh の置き場。
    pub base: Va,
    /// 済めばシグナルになるイベント。
    pub event: Option<ObjectId>,
    /// イベントのハンドルの下位のビットが立っていて、完了ポートに知らせない。
    pub silent: bool,
}

/// SetFileCompletionNotificationModes で消した知らせ (一度消すと戻らない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Quiet {
    /// すぐに成功した転送を完了ポートへ知らせない。
    pub port: bool,
    /// ファイルの合図を立てない。
    pub handle: bool,
}

impl Lamp {
    /// `process` が持つなら、端の合図。
    ///
    /// # 契約
    /// - 後: 持つプロセスなら合図、他は `None` @test(the_table_keeps_ends_and_links_together)
    #[must_use]
    pub fn held_by(self, process: ProcessId) -> Option<ObjectId> {
        (self.process == process).then_some(self.object)
    }
}

impl After {
    /// 端の合図 `lamp` で待つ呼び出し `work` の、済んだ後の合図。
    #[must_use]
    pub const fn of(lamp: Lamp, work: &Work) -> After {
        After { lamp, value: after(lamp.overlapped, work) }
    }
}

/// 呼び出し `work` が成功したときの、端の合図の値 (`None` は変えない)。OVERLAPPED の無い呼び出しの規則。
///
/// # 契約
/// - 後: 読み書きは非同期の端だけがシグナル、流しきりは同期の端だけがシグナル、問い合わせと読み方の変更はシグナル、覗き見・切断・つなぎ・往復は同期の端がシグナルで非同期の端がシグナルでない @test(signals_follow_the_measured_table)
#[must_use]
pub const fn after(overlapped: bool, work: &Work) -> Option<u32> {
    match work {
        Work::Read(_) | Work::Write(_) => if overlapped { Some(1) } else { None },
        Work::Flush => if overlapped { None } else { Some(1) },
        Work::Reshape(_) | Work::Look => Some(1),
        Work::Peek(_) | Work::Disconnect | Work::Connect | Work::Trade(..) => Some(if overlapped { 0 } else { 1 }),
    }
}

/// 取り消す要求の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// このスレッドの頼んだ全て (CancelIo)。
    Thread(ThreadId),
    /// 呼んだプロセスの、この番地の OVERLAPPED の要求 (CancelIoEx)。
    Overlapped(Va),
    /// 呼んだプロセスの全て (CancelIoEx の NULL)。
    All,
}
