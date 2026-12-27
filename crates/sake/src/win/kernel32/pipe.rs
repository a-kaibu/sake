//! パイプ (kernel32 の CreatePipe・CreateNamedPipe の端と、その ReadFile・WriteFile・FlushFileBuffers・CloseHandle)。
//!
//! 中身と待ちの規則は [`link`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden と guest/nuldevice.golden)。
//!
//! パイプの表はシステム全体に一つで、別のプロセスの端ともつながる ([`crate::win::Windows::exchange`])。名前の読み方は [`names`]、作って
//! 開くのは [`named`]、端への問い合わせと頼みは [`control`] にある。

use sake_save::Save;
use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::pipe::info::{DEFAULT_ROOM, Made, self, message_left};
pub use sake_kernel32_core::pipe::rights::Rights;
use sake_ordered::{BTreeMap, BTreeSet};

use kome::{ObjectId, ProcessId, ProcessPhase, SignalOp, ThreadId, WaitOutcome};

use crate::end::End;
use crate::guest::Va;
use crate::host::{FoldedPath, Written};
use crate::win::abi::{self, Guest};
use crate::win::api::FALSE;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::{Side as Touch, WinError};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::overlapped::Quiet;
use crate::win::kernel32::ports::{Binding, Packet, PortKey};
use crate::win::kernel32::notice;
use crate::win::kernel32::notice::Notice;
use crate::win::kernel32::overlapped::Status;
use crate::win::{Reply, state};

pub mod later;
pub mod named;
pub mod waits;
use self::later::{After, Lamp, Later};
pub use sake_kernel32_core::pipe::link::{Built, Done, Link, Mode, Side, Stage, Ticket, Work};

/// ERROR_BROKEN_PIPE: 相手の端が閉じて、読むものが無い。
pub(super) const BROKEN_PIPE: WinError = WinError::code::<109>();
/// ERROR_BAD_PIPE: 頼みに合わない段階か読み方。
pub(super) const BAD_PIPE: WinError = WinError::code::<230>();
/// ERROR_PIPE_BUSY: 空いているパイプが無いか、読んでいないものがある。
pub(super) const PIPE_BUSY: WinError = WinError::code::<231>();
/// ERROR_NO_DATA: 相手の端が閉じた書き込みと、待たない端の空の読み出し。
pub const NO_DATA: WinError = WinError::code::<232>();
/// ERROR_PIPE_NOT_CONNECTED: サーバーが切った。
pub(super) const PIPE_NOT_CONNECTED: WinError = WinError::code::<233>();
/// ERROR_MORE_DATA: メッセージに読み残しがある。
pub const MORE_DATA: WinError = WinError::code::<234>();
/// ERROR_PIPE_CONNECTED: もうつながっている。
pub(super) const PIPE_CONNECTED: WinError = WinError::code::<535>();
/// ERROR_PIPE_LISTENING: 相手を待っている。
pub(super) const PIPE_LISTENING: WinError = WinError::code::<536>();

/// パイプの端の識別 (ハンドルの指すもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct EndKey(u32);

/// つながりの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct LinkKey(u32);

impl LinkKey {
    /// ファイルの番号 (両方の端とその写しは同じ、別のパイプは違う、0 でない値)。
    ///
    /// # 契約
    /// - 後: 識別より 1 大きい値 @kani(pipe_file_numbers)
    ///
    /// 篩型で絞らない: 識別はどの値でも (1 を足すだけ)
    fn number(self) -> u64 {
        u64::from(self.0).saturating_add(1)
    }
}

/// 同じ名前の最初のパイプが決めた作り (名前の無いパイプは一つだけの名前として扱う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Family {
    /// 同じ名前で作ったパイプの集まりの番号。
    #[save(1)]
    pub number: u32,
    /// 書いた区切りを残すか。
    #[save(2)]
    pub message: bool,
    /// 他の計算機からの接続を断るか。
    #[save(3)]
    pub local: bool,
    /// クライアントからサーバーへ流れるか。
    #[save(4)]
    pub inward: bool,
    /// サーバーからクライアントへ流れるか。
    #[save(5)]
    pub outward: bool,
    /// 同時に作れる数。
    #[save(6)]
    pub most: u32,
    /// WaitNamedPipe が時間を渡されないときに待つミリ秒。
    #[save(7, absent = named::DEFAULT_PATIENCE)]
    pub patience: u32,
}

/// 開いているパイプと、待っているスレッドの済んだ答え (システム全体)。
#[derive(Debug, Default, Save)]
pub struct Pipes {
    /// 開いている端。
    #[save(1)]
    pub ends: BTreeMap<EndKey, Open>,
    /// つながり (作った順)。
    #[save(2)]
    links: BTreeMap<LinkKey, Pipe>,
    /// 次の端・つながり・集まりの番号。
    #[save(3)]
    next: u32,
    /// 次の呼び出しの印。
    #[save(4)]
    ticket: u64,
    /// 済んでいない呼び出しを頼んだスレッド。
    #[save(5)]
    pub askers: BTreeMap<Ticket, Asker>,
    /// 起こしたスレッドが受け取る答え。
    #[save(6)]
    pub done: BTreeMap<ThreadId, Done>,
    /// 名前のパイプの空きを待つスレッド。
    #[save(7, absent = waits::Waiters::default())]
    pub waiters: waits::Waiters,
    /// 休んでいるプロセスの完了ポートへ届ける知らせ。呼び出しの終わりに届けて空にする。
    #[save(8, absent = Vec::new())]
    outbox: Vec<(ProcessId, PortKey, Packet)>,
    /// 外から書く標準入力のつながり (書く側を閉じたら `None`)。
    #[save(9, absent = None)]
    input: Option<LinkKey>,
}

/// 呼び出しを頼んで待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asker {
    /// 待っているスレッド。
    #[save(1)]
    pub thread: ThreadId,
    /// スレッドのプロセス。
    #[save(2)]
    pub process: ProcessId,
    /// 待つスレッドを起こす合図 (待ち始めるまでは無い)。
    #[save(3)]
    pub signal: Option<ObjectId>,
    /// 済んだときの端の合図 (OVERLAPPED の要求は持たない)。
    #[save(4, absent = None)]
    pub after: Option<After>,
    /// 後で結果を書く非同期の要求 (待たせたスレッドは無い)。
    #[save(5, absent = None)]
    pub later: Option<Later>,
}

/// 開いている端。
#[derive(Clone, Copy, Debug, Save)]
pub struct Open {
    #[save(1)]
    link: LinkKey,
    #[save(2)]
    side: Side,
    #[save(3)]
    rights: Rights,
    /// 端を指すハンドルの数。
    #[save(4)]
    handles: u32,
    /// 位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    #[save(5)]
    at: u64,
    /// 端の合図 (名前の無いパイプの端には無い)。
    #[save(6, absent = None)]
    pub lamp: Option<Lamp>,
    /// 結んだ完了ポート。
    #[save(7, absent = None)]
    pub bound: Option<Binding>,
    /// SetFileCompletionNotificationModes で消した知らせ。
    #[save(8, absent = Quiet::default())]
    pub quiet: Quiet,
}

/// 一つのパイプ。
#[derive(Debug, Save)]
pub struct Pipe {
    /// 中身と待ち。
    #[save(1)]
    pub link: Link,
    /// 名前 (名前の無いパイプは `None`)。
    #[save(2)]
    name: Option<FoldedPath>,
    /// 同じ名前のパイプの仲間。
    #[save(3)]
    pub family: Family,
    /// 作るときに渡した、サーバーの端の書く側と読む側の大きさ。
    #[save(4)]
    sizes: [u32; 2],
    /// サーバーの端が開いているか。
    #[save(5)]
    served: bool,
    /// 今つながっているクライアントの端。サーバーが切れば外れる。
    #[save(6)]
    client: Option<EndKey>,
    /// サーバーの端を作ったプロセスの番号 (外から渡す標準入力と、この欄の無い保存には無い)。
    #[save(7, absent = None)]
    maker: Option<u32>,
    /// 最後につないだクライアントのプロセスの番号。クライアントが閉じても残り、サーバーが切ると消える。
    #[save(8, absent = None)]
    caller: Option<u32>,
}

/// 端の問い合わせの答えを書く所 (0 は書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// GetNamedPipeInfo: 作り・書く側の大きさ・読む側の大きさ・作れる数。
    #[save(1)]
    Info(#[save(1)] [u32; 4]),
    /// GetNamedPipeHandleState: 読み方と待ち方・開いている数。
    #[save(2)]
    State(#[save(1)] [u32; 2]),
}

/// 待っているパイプの呼び出しの、答えを書く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Outs {
    /// ReadFile・TransactNamedPipe: バッファと転送量。
    #[save(1)]
    Read {
        /// 読み込む先。
        #[save(1)]
        buffer: Va,
        /// 転送量を書く所 (0 なら書かない)。
        #[save(2)]
        count: Va,
    },
    /// WriteFile: 転送量。
    #[save(2)]
    Write {
        /// 転送量を書く所 (0 なら書かない)。
        #[save(1)]
        count: Va,
    },
    /// 書くものの無い関数 (FlushFileBuffers・ConnectNamedPipe・DisconnectNamedPipe・SetNamedPipeHandleState)。
    #[save(3)]
    Nothing,
    /// PeekNamedPipe: バッファ・見たバイト数・読める数・残りの数 (0 は書かない)。
    #[save(4)]
    Peek(#[save(1)] [u32; 4]),
    /// 端 `end` の問い合わせ。
    #[save(5)]
    Asked {
        /// 問い合わせた端。
        #[save(1)]
        end: EndKey,
        /// 書く所。
        #[save(2)]
        at: Asked,
    },
}

impl Pipes {
    /// 休んでいるプロセスへ届ける知らせを取り出す。
    ///
    /// # 契約
    /// - 後: 積んだ順の知らせを返し、空にする @test(sake::guests npchild::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn take_outbox(&mut self) -> Vec<(ProcessId, PortKey, Packet)> {
        core::mem::take(&mut self.outbox)
    }

    /// 使っていない番号。
    ///
    /// # 契約
    /// - 後: 前に渡した番号と違う (一巡するまで) @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.next
    ///
    /// 篩型で絞らない: 番号はどの値でも (区別するだけ)
    #[flux_rs::spec(fn(&mut Pipes) -> u32)]
    pub const fn fresh(&mut self) -> u32 {
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        number
    }

    /// サーバーの端の開いたパイプ `pipe` を足し、その端を返す。
    ///
    /// # 契約
    /// - 後: 権利 `rights` のサーバーの端がある。ハンドルの数は 1 @test(sake::guests npname::the_default_host_matches_windows)
    /// - 変える: self.ends, self.links, self.next
    ///
    /// 篩型で絞らない: 値はどの値でも (比べて渡すだけ)
    #[flux_rs::spec(fn(&mut Pipes, Link, Family, Option<FoldedPath>, [u32; 2], (Rights, Option<Lamp>)) -> EndKey)]
    pub fn serve(&mut self, link: Link, family: Family, name: Option<FoldedPath>, sizes: [u32; 2], (rights, lamp): (Rights, Option<Lamp>)) -> EndKey {
        let key = LinkKey(self.fresh());
        self.links.insert(key, Pipe { link, name, family, sizes, served: true, client: None, maker: None, caller: None });
        self.open(key, Side::Server, rights, lamp)
    }

    /// つながり `link` の `side` の端を足す。
    ///
    /// # 契約
    /// - 後: 権利 `rights`・位置 0 の端がある。ハンドルの数は 1 @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self.ends, self.next
    fn open(&mut self, link: LinkKey, side: Side, rights: Rights, lamp: Option<Lamp>) -> EndKey {
        let end = EndKey(self.fresh());
        self.ends.insert(end, Open { link, side, rights, handles: 1, at: 0, lamp, bound: None, quiet: Quiet::default() });
        end
    }

    /// 端 `end` を開いたプロセスの番号 `process` を覚える。
    ///
    /// # 契約
    /// - 後: サーバーの端なら作ったプロセス、クライアントの端ならつないだプロセス。端が無ければ何もしない @test(sake::guests procmisc::the_default_host_matches_windows)
    /// - 変える: self.links
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    pub fn claimed(&mut self, end: EndKey, process: u32) {
        let Some(open) = self.ends.get(&end) else { return };
        let side = open.side;
        let Some(pipe) = self.links.get_mut(&open.link) else { return };
        match side {
            Side::Server => pipe.maker = Some(process),
            Side::Client => pipe.caller = Some(process),
        }
    }

    /// 端 `end` のつながりの、`side` の側を開いたプロセスの番号。
    ///
    /// # 契約
    /// - 後: つながりから外れた端は ERROR_PIPE_NOT_CONNECTED、相手を待つか切ったつながりのクライアントは ERROR_NOT_FOUND。覚えていない (外から渡す標準入力と古い保存) なら `None` @test(sake::guests procmisc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 端はどの値でも (表を引くだけ)
    #[must_use]
    pub fn opener(&self, end: EndKey, side: Side) -> Option<Result<u32, WinError>> {
        let Some((_, _, pipe)) = self.joined(end) else { return Some(Err(PIPE_NOT_CONNECTED)) };
        match (side, pipe.maker, pipe.caller, pipe.client) {
            (Side::Server, Some(maker), ..) => Some(Ok(maker)),
            (Side::Client, _, Some(caller), _) => Some(Ok(caller)),
            (Side::Client, _, None, None) => Some(Err(WinError::code::<1168>())),
            (Side::Server, None, ..) | (Side::Client, _, None, Some(_)) => None,
        }
    }

    /// つながり `key` に権利 `rights` のクライアントの端をつなぐ。
    ///
    /// # 契約
    /// - 前: 段階は [`Stage::Listening`] @caller
    /// - 拒む: つながりが無ければ `None`
    /// - 後: つながった端 @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    pub fn join(&mut self, key: LinkKey, rights: Rights, lamp: Option<Lamp>) -> Option<EndKey> {
        if !self.links.contains_key(&key) {
            return None;
        }
        let end = self.open(key, Side::Client, rights, lamp);
        let pipe = self.links.get_mut(&key)?;
        pipe.link.join(!lamp.is_some_and(|lamp| lamp.overlapped));
        pipe.client = Some(end);
        Some(end)
    }

    /// 書き終えて書く端の閉じたパイプの、`bytes` を読む端 (`sake run` の標準入力)。
    ///
    /// # 契約
    /// - 後: 読む端は `bytes` を読み終えると ERROR_BROKEN_PIPE @test(sake::guests stdinpipe::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 読ませるバイトはどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Pipes, &[u8]) -> EndKey)]
    pub(in crate::win) fn finished_input(&mut self, bytes: &[u8]) -> EndKey {
        let family = self.nameless();
        self.serve(Link::ended(bytes), family, None, [DEFAULT_ROOM; 2], (Rights::READ_END, None))
    }

    /// 書く側を外 (`Session`) が持つパイプの読む端 (後から書く標準入力)。
    ///
    /// # 契約
    /// - 後: 読む端は [`feed_input`] で書くまで読みを待たせる @test(a_session_reads_input_as_it_is_fed)
    /// - 変える: self
    pub(in crate::win) fn open_input(&mut self) -> EndKey {
        let family = self.nameless();
        let key = LinkKey(self.fresh());
        self.links.insert(key, Pipe { link: Link::opened(), name: None, family, sizes: [DEFAULT_ROOM; 2], served: true, client: None, maker: None, caller: None });
        self.input = Some(key);
        self.open(key, Side::Server, Rights::READ_END, None)
    }

    /// 後から書く標準入力で、ゲストがまだ読んでいないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてある長さ。開いていなければ 0 @test(a_session_reads_input_as_it_is_fed)
    pub(in crate::win) fn input_unread(&self) -> usize {
        self.input.and_then(|key| self.links.get(&key)).map(|pipe| pipe.link.unread()).absent(Absent::Unset, 0)
    }

    /// 名前の無いパイプの作り。
    ///
    /// # 契約
    /// - 後: バイトのパイプで、一つだけの集まり @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.next
    pub const fn nameless(&mut self) -> Family {
        Family { number: self.fresh(), message: false, local: false, inward: true, outward: false, most: 1, patience: 0 }
    }

    /// 端 `end` の権利。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ内部の不変条件の違反
    /// - 後: 開いたときに得た権利 @test(sake::guests npstate::the_default_host_matches_windows)
    pub fn rights(&self, end: EndKey) -> Result<Rights, End> {
        Ok(self.ends.get(&end).ok_or(state("ハンドルの指すパイプの端が無い"))?.rights)
    }

    /// 端 `end` のつながり。サーバーが切って外れた端なら `None`。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、つながりから外れていれば `None`
    /// - 後: 端の指すつながりと、どちらの端か @test(sake::guests npstate::the_default_host_matches_windows)
    #[must_use]
    pub fn joined(&self, end: EndKey) -> Option<(LinkKey, Side, &Pipe)> {
        let open = self.ends.get(&end)?;
        let pipe = self.links.get(&open.link)?;
        let holds = match open.side {
            Side::Server => pipe.served,
            Side::Client => pipe.client == Some(end),
        };
        holds.then_some((open.link, open.side, pipe))
    }

    /// 端 `end` のハンドルを一つ写した。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: その端のハンドルの数を一つ増やす @test(sake::guests pipedup::the_default_host_matches_windows)
    /// - 変える: self.ends
    #[flux_rs::spec(fn(&mut Pipes, EndKey) -> Option<()>)]
    pub fn duplicated(&mut self, end: EndKey) -> Option<()> {
        let open = self.ends.get_mut(&end)?;
        open.handles = open.handles.saturating_add(1);
        Some(())
    }

    /// `end` の端に済んでいない呼び出しがあるか。
    ///
    /// # 契約
    /// - 後: つながっている端の [`Link::busy`] @test(sake::guests pipe::the_default_host_matches_windows)
    #[must_use]
    pub fn busy(&self, end: EndKey) -> bool {
        self.joined(end).is_some_and(|(_, side, pipe)| pipe.link.busy(side))
    }

    /// `end` の端の合図。
    ///
    /// # 契約
    /// - 拒む: 名前の無いパイプの端と、開いていない端は `None`
    /// - 後: 端の合図 @test(sake::guests npasync::the_default_host_matches_windows)
    #[must_use]
    pub fn lamp(&self, end: EndKey) -> Option<Lamp> {
        self.ends.get(&end)?.lamp
    }

    /// `process` が `end` の端を待つときの kome の合図。
    ///
    /// # 契約
    /// - 拒む: 合図の無い端と、他のプロセスの持つ合図と、読み書きで待つ呼び出しのある同期の端は `None`
    /// - 後: 端の合図 @test(sake::guests npasync::the_default_host_matches_windows)
    pub(in crate::win) fn waited(&self, end: EndKey, process: ProcessId) -> Option<ObjectId> {
        if self.busy(end) { None } else { self.lamp(end)?.held_by(process) }
    }

    /// `end` の端の位置と、長さに見える数 (読まれていないバイトの数)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None` (メモリにある量は 64 ビットに収まる)
    /// - 後: 端の位置と、その端が読めるバイトの数。サーバーが切った端の数は ERROR_PIPE_NOT_CONNECTED @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests npopen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はゲストが決める
    #[must_use]
    pub fn extent(&self, end: EndKey) -> Option<(u64, Result<u64, WinError>)> {
        let at = self.ends.get(&end)?.at;
        Some((at, match self.joined(end) {
            Some((_, side, pipe)) => Ok(u64::try_from(pipe.link.held(side)).ok()?),
            None => Err(PIPE_NOT_CONNECTED),
        }))
    }

    /// `end` の端のファイルの番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 両方の端で同じ番号 @test(sake::guests pipedup::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (区別するだけ)
    #[must_use]
    pub fn number(&self, end: EndKey) -> Option<u64> {
        Some(self.ends.get(&end)?.link.number())
    }

    /// `end` の端の位置を `position` にする。
    ///
    /// # 契約
    /// - 後: 開いていれば、その端の位置だけが変わる @test(sake::guests nuldevice::the_default_host_matches_windows)
    /// - 変える: self.ends
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Pipes, EndKey, u64))]
    pub fn seek(&mut self, end: EndKey, position: u64) {
        if let Some(open) = self.ends.get_mut(&end) {
            open.at = position;
        }
    }

    /// 端 `end` の呼び出し `work` を頼む。
    ///
    /// # 契約
    /// - 後: つながっていれば頼み (答えは [`advance`] が渡す)、サーバーが切った端なら [`sake_kernel32_core::pipe::link::cut`] の答えを返す @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    pub fn ask(&mut self, end: EndKey, asker: Asker, work: Work) -> Asking {
        let Some((key, side, _)) = self.joined(end) else { return Asking::Cut(sake_kernel32_core::pipe::link::cut(&work)) };
        let ticket = Ticket(self.ticket);
        self.ticket = self.ticket.wrapping_add(1);
        self.askers.insert(ticket, asker);
        if let Some(pipe) = self.links.get_mut(&key) {
            pipe.link.submit(side, ticket, work);
        }
        Asking::Asked(key, ticket)
    }

    /// 端 `end` のハンドルを一つ閉じる。最後のハンドルなら端を閉じ、答えを配るつながりを返す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ内部の不変条件の違反
    /// - 後: 最後のハンドルなら端は無くなり、相手の端で待つ呼び出しが済む。手放す合図を添える @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 端を外した後で、指すパイプの無いことが分かる
    fn closed(&mut self, end: EndKey) -> Result<(Option<LinkKey>, Option<Lamp>), End> {
        let joined = self.joined(end).map(|(key, side, _)| (key, side));
        let open = self.ends.get_mut(&end).ok_or(state("閉じるハンドルの指すパイプの端が無い"))?;
        open.handles = open.handles.saturating_sub(1);
        if open.handles > 0 {
            return Ok((None, None));
        }
        let lamp = open.lamp;
        self.ends.remove(&end);
        let Some((key, side)) = joined else { return Ok((None, lamp)) };
        let pipe = self.links.get_mut(&key).ok_or(state("端の指すパイプが無い"))?;
        match side {
            Side::Server => pipe.served = false,
            Side::Client => pipe.client = None,
        }
        pipe.link.close(side);
        Ok((Some(key), lamp))
    }

    /// 端 `end` の問い合わせの答え (書く所と値)。
    ///
    /// # 契約
    /// - 拒む: つながりから外れていれば内部の不変条件の違反
    /// - 後: 作り・大きさ・数か、読み方と待ち方 `mode` と開いているサーバーの端の数 @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (比べて渡すだけ)
    fn told(&self, end: EndKey, mode: Mode, asked: Asked) -> Result<[(u32, u32); 4], End> {
        let (_, side, pipe) = self.joined(end).ok_or(state("問い合わせた端のつながりが無い"))?;
        Ok(match asked {
            Asked::Info([flags, out, input, most]) => {
                let [out_size, in_size] = pipe.sizes;
                [(flags, info::kind(side, Made { message: pipe.family.message, local: pipe.family.local })), (out, out_size), (input, in_size), (most, pipe.family.most)]
            }
            Asked::State([way, instances]) => [(way, info::way(mode)), (instances, self.instances(pipe.family)?), (0, 0), (0, 0)],
        })
    }

    /// 集まり `family` の開いているサーバーの端の数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反
    /// - 後: 同じ名前で作ったパイプのうち、サーバーの端の開いているものの数 @test(sake::guests npname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数は表を数えるだけ
    fn instances(&self, family: Family) -> Result<u32, End> {
        short(self.links.values().filter(|pipe| pipe.served && pipe.family.number == family.number).count())
    }

    /// `thread` の非同期の要求がある端と、頼んだプロセス。
    ///
    /// # 契約
    /// - 後: 端ごとに一つ @test(sake::guests npasync::the_default_host_matches_windows)
    fn requested(&self, thread: ThreadId) -> BTreeSet<(EndKey, ProcessId)> {
        let mut ends = BTreeSet::new();
        for asker in self.askers.values() {
            if asker.thread == thread
                && let Some(later) = asker.later
            {
                ends.insert((later.end, asker.process));
            }
        }
        ends
    }

    /// 終わったスレッドの呼び出しと答えを捨て、呼び出しのあったつながりを返す。
    ///
    /// # 契約
    /// - 後: `thread` の呼び出しも答えも残らない @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self
    fn forget(&mut self, thread: ThreadId) -> Vec<LinkKey> {
        self.done.remove(&thread);
        self.waiters.forget(thread);
        let mut gone = Vec::new();
        for (ticket, asker) in &self.askers {
            if asker.thread == thread {
                gone.push(*ticket);
            }
        }
        self.askers.retain(|_, asker| asker.thread != thread);
        let mut keys = Vec::new();
        for (key, pipe) in &mut self.links {
            // 前のものが消えると、並んでいた呼び出しが進む。
            if gone.iter().fold(false, |found, ticket| pipe.link.cancel(*ticket) | found) {
                keys.push(*key);
            }
        }
        keys
    }
}

/// 頼んだ呼び出し。
pub enum Asking {
    /// つながりと印。
    Asked(LinkKey, Ticket),
    /// つながりから外れた端の答え。
    Cut(Done),
}

/// つながり `key` の呼び出しを進め、済んだものの答えを覚えて待っているスレッドを起こす。`me` は今呼んでいる (待っていない) スレッド。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 進められる呼び出しを全て済ませ、`me` の他のスレッドを済んだ順に起こす。終わったプロセスのスレッドは起こさない。サーバーが切ればクライアントの端は外れ、両方の端が無くなればつながりを忘れる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 答えを覚えた後で起こす途中で止まる
pub fn advance(dll: &mut Kernel32, env: &mut Env<'_>, key: LinkKey, (current, me): (ProcessId, Option<ThreadId>)) -> Result<(), End> {
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(()) };
    for (ticket, done) in pipe.link.settle() {
        let Some(asker) = dll.pipes.askers.remove(&ticket) else { continue };
        if let Some(request) = asker.later {
            later::finished(dll, env, (current, asker.process), &request, done)?;
            continue;
        }
        if env.kernel.process_phase(asker.process) != Ok(ProcessPhase::Alive) {
            continue;
        }
        if let Some(after) = asker.after {
            after.apply(env, &done)?;
        }
        dll.pipes.done.insert(asker.thread, done);
        if Some(asker.thread) != me {
            let signal = asker.signal.ok_or(state("待っているスレッドを起こす合図が無い"))?;
            env.kernel.signal(asker.process, signal, SignalOp::Set(1))?;
        }
    }
    let pipes = &mut dll.pipes;
    let Some(pipe) = pipes.links.get_mut(&key) else { return Ok(()) };
    match pipe.link.stage() {
        Stage::Listening | Stage::Disconnected => {
            pipe.client = None;
            pipe.caller = None;
        }
        Stage::Connected | Stage::Closing => {}
    }
    let name = if pipes.waiters.is_empty() { None } else { pipe.name.clone() };
    if !pipe.served && pipe.client.is_none() {
        pipes.links.remove(&key);
    }
    match name {
        Some(name) => waits::stir(dll, env, &name),
        None => Ok(()),
    }
}

/// 後から書く標準入力へ `bytes` を書き、待つ読みを起こす。読む端が全て閉じたか、書く側を閉じた後なら
/// [`Written::Unread`]。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 読む端があれば、書いた順に読まれる @test(a_session_reads_input_as_it_is_fed)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 書いた後で起こす途中で止まる
pub(in crate::win) fn feed_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, bytes: &[u8]) -> Result<Written, End> {
    let Some(key) = dll.pipes.input else { return Ok(Written::Unread) };
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(Written::Unread) };
    pipe.link.feed(bytes);
    advance(dll, env, key, (current, None))?;
    Ok(Written::All)
}

/// 後から書く標準入力の書く側を閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: ゲストは残りを読むと ERROR_BROKEN_PIPE。もう一度呼んでも何もしない @test(a_session_reads_input_as_it_is_fed)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 閉じた後で起こす途中で止まる
pub(in crate::win) fn close_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>) -> Result<(), End> {
    let Some(key) = dll.pipes.input.take() else { return Ok(()) };
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(()) };
    pipe.link.close(Side::Client);
    advance(dll, env, key, (current, None))
}

/// スレッド `thread` が終わった。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: `thread` の呼び出しも答えも残らず、その呼び出しの後ろに並んでいた呼び出しを進める @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 呼び出しを捨てた後で起こす途中で止まる
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    for (end, process) in dll.pipes.requested(thread) {
        later::cancel(dll, env, end, (current, process), later::Which::Thread(thread))?;
    }
    for key in dll.pipes.forget(thread) {
        advance(dll, env, key, (current, None))?;
    }
    Ok(())
}

/// パイプの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図の他で解けたか、答えが無ければ内部の不変条件の違反
/// - 後: 覚えてある答えの [`answer`] の返事 @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] に従う
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, notice: Option<Notice>, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("パイプの待ちが合図の他で解けた"));
    }
    let thread = ctx.thread();
    let done = ctx.dll_mut().pipes.done.remove(&thread).ok_or(state("起こしたスレッドのパイプの答えが無い"))?;
    let reply = answer(ctx, done, outs, notice)?;
    if let Some(notice) = notice {
        notice::left(ctx, notice)?;
    }
    Ok(reply)
}

/// 済んだ呼び出しの答えをゲストへ書く。
///
/// # 契約
/// - 拒む: 呼び出しと書く所の種類が合わなければ内部の不変条件の違反
/// - 後: 読んだか見たバイト・数を書いて TRUE (最後のエラーは変えない)。メッセージの読み残しは書いた後で ERROR_MORE_DATA、失敗は何も書かずにそのエラーで FALSE。バッファに書けなければその誤り、数を書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
pub fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, done: Done, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let mut status = Status::Success;
    let (bytes, buffer, numbers) = match (done, outs) {
        (Done::Refused(refused) | Done::Failed(refused), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => return notice::finished(ctx, notice, refused, 0),
        (Done::Fine, Outs::Nothing) => return notice::finished(ctx, notice, Status::Success, 0),
        (Done::Read(bytes, more), Outs::Read { buffer, count }) => {
            let len = short(bytes.len())?;
            if more {
                status = Status::MoreData;
            }
            (bytes, buffer, [(count.get(), len), (0, 0), (0, 0), (0, 0)])
        }
        (Done::Wrote(len), Outs::Write { count }) => (Vec::new(), Va::new(0), [(count.get(), short(len)?), (0, 0), (0, 0), (0, 0)]),
        (Done::Peeked { bytes, held, left }, Outs::Peek([buffer, count, available, rest])) => {
            let len = short(bytes.len())?;
            let left = match left {
                Some(left) => short(left)?,
                None => message_left(len),
            };
            (bytes, Va::new(buffer), [(count, len), (available, short(held)?), (rest, left), (0, 0)])
        }
        (Done::Looked(mode), Outs::Asked { end, at }) => (Vec::new(), Va::new(0), ctx.dll().pipes.told(end, mode, at)?),
        (Done::Fine | Done::Read(..) | Done::Wrote(_) | Done::Peeked { .. } | Done::Looked(_), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => return Err(state("パイプの答えと書く所の種類")),
    };
    // 数は、バッファに書けなくても書く (guest/pipe.golden の peek.badbuffer)。バッファの無い覗き見は、数だけを書く。
    let fault = if bytes.is_empty() || buffer == Va::new(0) { None } else { abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.err() };
    for (at, number) in numbers {
        if at != 0
            && let Err(reply) = ctx.write_or_raise(Va::new(at), &number.to_le_bytes())?
        {
            return Ok(reply);
        }
    }
    let [(_, len), ..] = numbers;
    match fault {
        Some(fault) => {
            if let Some(notice) = notice
                && let Err(reply) = notice::settled(ctx, notice, status, len)?
            {
                return Ok(reply);
            }
            ctx.fail(WinError::of_buffer(fault, Touch::Out), FALSE)
        }
        None => notice::finished(ctx, notice, status, len),
    }
}

/// パイプの量を、ゲストに見せる 32 ビットの数にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反
/// - 後: 同じ数 @test(sake::guests pipe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 量はどの値でも (収まりを確かめるだけ)
fn short(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("32 ビットに収まらないパイプの量"))
}

/// パイプの端のハンドルを閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 最後のハンドルなら端を閉じ、相手の端で待つ呼び出しを済ませ、両方の端が無くなればつながりを忘れる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 端を閉じた後で起こす途中で止まる
pub fn close(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, end: EndKey) -> Result<(), End> {
    let (key, lamp) = dll.pipes.closed(end)?;
    if let Some(key) = key {
        advance(dll, env, key, (current, None))?;
    }
    match lamp {
        Some(lamp) => lamp.release(env),
        None => Ok(()),
    }
}

#[cfg(kani)]
mod proofs;
