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
use sake_kernel32_core::pipe::info::{DEFAULT_ROOM, Made, self, message_left, room};
pub(super) use sake_kernel32_core::pipe::rights::Rights;
use crate::win::args::DataLength;
use sake_ordered::{BTreeMap, BTreeSet};

use kome::{Deadline, Interruptible, ObjectId, ProcessId, ProcessPhase, SignalOp, ThreadId, WaitMode, WaitOutcome, WaitStart};
use sake_cpu::exec::Access;

use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{FoldedPath, Written};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::{Side as Touch, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::overlapped::Quiet;
use crate::win::kernel32::ports::{Binding, Packet, PortKey};
use crate::win::kernel32::notice::{self, Area, Notice};
use crate::win::kernel32::overlapped::Status;
use crate::win::kernel32::park::signal_of;
use crate::win::{Pending, Reply, state};

pub mod control;
pub mod later;
pub mod named;
pub mod names;
pub mod waits;
use self::later::{After, Lamp, Later};
use sake_kernel32_core::pipe::link::{Built, Done, Link, Mode, Side, Stage, Ticket, Work};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreatePipe", create_pipe),
    api!(Kernel32, "PeekNamedPipe", portable peek_named_pipe),
];

/// ERROR_BROKEN_PIPE: 相手の端が閉じて、読むものが無い。
pub(super) const BROKEN_PIPE: WinError = WinError::code::<109>();
/// ERROR_BAD_PIPE: 頼みに合わない段階か読み方。
pub(super) const BAD_PIPE: WinError = WinError::code::<230>();
/// ERROR_PIPE_BUSY: 空いているパイプが無いか、読んでいないものがある。
pub(super) const PIPE_BUSY: WinError = WinError::code::<231>();
/// ERROR_NO_DATA: 相手の端が閉じた書き込みと、待たない端の空の読み出し。
pub(super) const NO_DATA: WinError = WinError::code::<232>();
/// ERROR_PIPE_NOT_CONNECTED: サーバーが切った。
pub(super) const PIPE_NOT_CONNECTED: WinError = WinError::code::<233>();
/// ERROR_MORE_DATA: メッセージに読み残しがある。
pub(super) const MORE_DATA: WinError = WinError::code::<234>();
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
struct LinkKey(u32);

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
pub(super) struct Family {
    /// 同じ名前で作ったパイプの集まりの番号。
    #[save(1)]
    number: u32,
    /// 書いた区切りを残すか。
    #[save(2)]
    message: bool,
    /// 他の計算機からの接続を断るか。
    #[save(3)]
    local: bool,
    /// クライアントからサーバーへ流れるか。
    #[save(4)]
    inward: bool,
    /// サーバーからクライアントへ流れるか。
    #[save(5)]
    outward: bool,
    /// 同時に作れる数。
    #[save(6)]
    most: u32,
    /// WaitNamedPipe が時間を渡されないときに待つミリ秒。
    #[save(7, absent = named::DEFAULT_PATIENCE)]
    patience: u32,
}

/// 開いているパイプと、待っているスレッドの済んだ答え (システム全体)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Pipes {
    /// 開いている端。
    #[save(1)]
    ends: BTreeMap<EndKey, Open>,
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
    askers: BTreeMap<Ticket, Asker>,
    /// 起こしたスレッドが受け取る答え。
    #[save(6)]
    done: BTreeMap<ThreadId, Done>,
    /// 名前のパイプの空きを待つスレッド。
    #[save(7, absent = waits::Waiters::default())]
    waiters: waits::Waiters,
    /// 休んでいるプロセスの完了ポートへ届ける知らせ。呼び出しの終わりに届けて空にする。
    #[save(8, absent = Vec::new())]
    outbox: Vec<(ProcessId, PortKey, Packet)>,
    /// 外から書く標準入力のつながり (書く側を閉じたら `None`)。
    #[save(9, absent = None)]
    input: Option<LinkKey>,
}

/// 呼び出しを頼んで待つスレッド。
#[derive(Clone, Copy, Debug, Save)]
struct Asker {
    #[save(1)]
    thread: ThreadId,
    #[save(2)]
    process: ProcessId,
    /// 待つスレッドを起こす合図 (待ち始めるまでは無い)。
    #[save(3)]
    signal: Option<ObjectId>,
    /// 済んだときの端の合図 (OVERLAPPED の要求は持たない)。
    #[save(4, absent = None)]
    after: Option<After>,
    /// 後で結果を書く非同期の要求 (待たせたスレッドは無い)。
    #[save(5, absent = None)]
    later: Option<Later>,
}

/// 開いている端。
#[derive(Clone, Copy, Debug, Save)]
struct Open {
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
    lamp: Option<Lamp>,
    /// 結んだ完了ポート。
    #[save(7, absent = None)]
    bound: Option<Binding>,
    /// SetFileCompletionNotificationModes で消した知らせ。
    #[save(8, absent = Quiet::default())]
    quiet: Quiet,
}

/// 一つのパイプ。
#[derive(Debug, Save)]
struct Pipe {
    /// 中身と待ち。
    #[save(1)]
    link: Link,
    /// 名前 (名前の無いパイプは `None`)。
    #[save(2)]
    name: Option<FoldedPath>,
    #[save(3)]
    family: Family,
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
    const fn fresh(&mut self) -> u32 {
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
    fn serve(&mut self, link: Link, family: Family, name: Option<FoldedPath>, sizes: [u32; 2], (rights, lamp): (Rights, Option<Lamp>)) -> EndKey {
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
    fn claimed(&mut self, end: EndKey, process: u32) {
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
    pub(super) fn opener(&self, end: EndKey, side: Side) -> Option<Result<u32, WinError>> {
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
    fn join(&mut self, key: LinkKey, rights: Rights, lamp: Option<Lamp>) -> Option<EndKey> {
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
    const fn nameless(&mut self) -> Family {
        Family { number: self.fresh(), message: false, local: false, inward: true, outward: false, most: 1, patience: 0 }
    }

    /// 端 `end` の権利。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ内部の不変条件の違反
    /// - 後: 開いたときに得た権利 @test(sake::guests npstate::the_default_host_matches_windows)
    pub(super) fn rights(&self, end: EndKey) -> Result<Rights, End> {
        Ok(self.ends.get(&end).ok_or(state("ハンドルの指すパイプの端が無い"))?.rights)
    }

    /// 端 `end` のつながり。サーバーが切って外れた端なら `None`。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、つながりから外れていれば `None`
    /// - 後: 端の指すつながりと、どちらの端か @test(sake::guests npstate::the_default_host_matches_windows)
    fn joined(&self, end: EndKey) -> Option<(LinkKey, Side, &Pipe)> {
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
    pub(in crate::win) fn duplicated(&mut self, end: EndKey) -> Option<()> {
        let open = self.ends.get_mut(&end)?;
        open.handles = open.handles.saturating_add(1);
        Some(())
    }

    /// `end` の端に済んでいない呼び出しがあるか。
    ///
    /// # 契約
    /// - 後: つながっている端の [`Link::busy`] @test(sake::guests pipe::the_default_host_matches_windows)
    pub(in crate::win) fn busy(&self, end: EndKey) -> bool {
        self.joined(end).is_some_and(|(_, side, pipe)| pipe.link.busy(side))
    }

    /// `end` の端の合図。
    ///
    /// # 契約
    /// - 拒む: 名前の無いパイプの端と、開いていない端は `None`
    /// - 後: 端の合図 @test(sake::guests npasync::the_default_host_matches_windows)
    fn lamp(&self, end: EndKey) -> Option<Lamp> {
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
    pub(super) fn extent(&self, end: EndKey) -> Option<(u64, Result<u64, WinError>)> {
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
    pub(super) fn number(&self, end: EndKey) -> Option<u64> {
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
    pub(super) fn seek(&mut self, end: EndKey, position: u64) {
        if let Some(open) = self.ends.get_mut(&end) {
            open.at = position;
        }
    }

    /// 端 `end` の呼び出し `work` を頼む。
    ///
    /// # 契約
    /// - 後: つながっていれば頼み (答えは [`advance`] が渡す)、サーバーが切った端なら [`sake_kernel32_core::pipe::link::cut`] の答えを返す @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    fn ask(&mut self, end: EndKey, asker: Asker, work: Work) -> Asking {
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
enum Asking {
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
fn advance(dll: &mut Kernel32, env: &mut Env<'_>, key: LinkKey, (current, me): (ProcessId, Option<ThreadId>)) -> Result<(), End> {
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

/// パイプの端に呼び出しを頼み、すぐ済めば答え、済まなければ待たせる。非同期の端の OVERLAPPED の要求は待たせない。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 済めば [`answer`] か [`later::at_once`] の返事。済まなければ、非同期の要求は覚えて ERROR_IO_PENDING、他は [`Pending::Pipe`] で待たせる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npasync::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しを頼んだ後で止まる
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, work: Work, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let width = needs::word(ctx);
    let lamp = ctx.dll().pipes.lamp(end);
    let request = lamp.filter(|lamp| lamp.overlapped).zip(notice);
    let after = lamp.filter(|_| request.is_none()).map(|lamp| After::of(lamp, &work));
    if request.is_some() {
        later::issued(ctx, end)?;
    }
    let (dll, _, env) = ctx.parts();
    let (key, ticket) = match dll.pipes.ask(end, Asker { thread, process, signal: None, after, later: None }, work) {
        Asking::Asked(key, ticket) => (key, ticket),
        Asking::Cut(done) => {
            if let Some(after) = after {
                after.apply(env, &done)?;
            }
            return answer(ctx, done, outs, None);
        }
    };
    advance(dll, env, key, (process, Some(thread)))?;
    let request = request.map(|(lamp, notice)| {
        let (buffer, count) = match outs {
            Outs::Read { buffer, count } => (buffer, count),
            Outs::Write { count } => (Va::new(0), count),
            Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. } => (Va::new(0), Va::new(0)),
        };
        let (bound, quiet) = dll.pipes.noticed(end);
        (Later { end, link: key, notice, buffer, lamp, width, port: bound.filter(|_| !notice.silent), quiet }, count)
    });
    if let Some(done) = dll.pipes.done.remove(&thread) {
        // すぐに断られた呼び出しは OVERLAPPED に結果を書かない。
        if matches!(done, Done::Refused(_)) {
            return answer(ctx, done, outs, None);
        }
        return match request {
            Some((request, count)) => later::at_once(ctx, &request, count, done),
            None => answer(ctx, done, outs, notice),
        };
    }
    if let Some(notice) = notice {
        notice::kept(ctx, notice)?;
    }
    if let Some((request, _)) = request {
        ctx.dll_mut().pipes.askers.get_mut(&ticket).ok_or(state("非同期の要求の頼み手が無い"))?.later = Some(request);
        return ctx.fail(WinError::IO_PENDING, FALSE);
    }
    let signal = signal_of(ctx, thread)?;
    ctx.dll_mut().pipes.askers.get_mut(&ticket).ok_or(state("待つ呼び出しの頼み手が無い"))?.signal = Some(signal);
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Pipe { outs, notice })),
        Ok(WaitStart::Done(_)) => Err(state("パイプを待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
    }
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
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, done: Done, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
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

/// ハンドル `handle` の指すパイプの端。
///
/// # 契約
/// - 拒む: コンソール・レジストリのキー・ソケットのハンドルは `api` の `Unsupported`
/// - 後: パイプの端。ファイルと NUL は `other`、他のハンドルと無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests npmessage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn end_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, other: WinError) -> Result<Result<EndKey, WinError>, End> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Pipe(end)) => Ok(Ok(end)),
        Some(Object::ConsoleOutput(_)) => Err(unsupported(api, Kernel32Case::ConsoleHandle)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(Object::File(_) | Object::Directory(_) | Object::Null) => Ok(Err(other)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// パイプの端 `end` を指す、継承の印が `inherit` の新しいハンドル。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `End`
/// - 後: `end` を指し、継承の印が `inherit` のハンドル @test(sake::guests childpipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 無変更
fn end_handle(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, inherit: bool) -> Result<Handle, End> {
    let handle = ctx.parts().1.handles.insert(Object::Pipe(end)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit);
    Ok(handle)
}

/// `CreatePipe(hReadPipe, hWritePipe, lpPipeAttributes, nSize)`。
///
/// # 契約
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、ハンドルが尽きれば `End`
/// - 後: 空のパイプの読む端と書く端のハンドルを書いて TRUE (最後のエラーは変えない)。置ける量は大きさ (0 なら 4096)。書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 端を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn create_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (read_at, write_at, attributes, size): (Va, Va, Va, DataLength)) -> Result<Reply, End> {
    let inherit = attributes.get() != 0 && crate::win::security::attributes(ctx.process(), ctx.env(), "CreatePipe", attributes.get())?;
    let size = room(size.0);
    let pipes = &mut ctx.dll_mut().pipes;
    let family = pipes.nameless();
    // 書く端は、作った時からつながっているクライアントの端になる。
    let read = pipes.serve(Link::new(Built { message: false, rooms: [host_len(size), 0], mode: Mode::default(), serial: true }), family, None, [size; 2], (Rights::READ_END, None));
    let write = pipes.joined(read).map(|(key, ..)| key).and_then(|key| pipes.join(key, Rights::WRITE_END, None)).ok_or(state("作ったパイプが無い"))?;
    let own = ctx.core().pid;
    for end in [read, write] {
        ctx.dll_mut().pipes.claimed(end, own);
    }
    for (at, end) in [(read_at, read), (write_at, write)] {
        let handle = end_handle(ctx, end, inherit)?;
        if let Err(reply) = ctx.write_or_raise(at, &handle.0.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `PeekNamedPipe(hNamedPipe, lpBuffer, nBufferSize, lpBytesRead, lpTotalBytesAvail, lpBytesLeftThisMessage)`。
///
/// # 契約
/// - 拒む: コンソールとレジストリのキーのハンドルは止める。[`start`] の拒むもの
/// - 後: 読む端なら、取り出さずに見たバイトと数を書いて TRUE。書く端は ERROR_ACCESS_DENIED、パイプでないハンドルは ERROR_INVALID_FUNCTION、無いハンドルは ERROR_INVALID_HANDLE、空で書く端が閉じていれば ERROR_BROKEN_PIPE で FALSE。同じハンドルの読み出しが待っていれば、それが済むまで待つ @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
fn peek_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, available, left): (Handle, Va, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "PeekNamedPipe";
    let end = match end_of(ctx, API, handle.0, WinError::INVALID_FUNCTION)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.dll().pipes.rights(end)?.has(Rights::READ) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Peek(host_len(len.0)), Outs::Peek([buffer.get(), count.get(), available.get(), left.get()]), None)
}

/// パイプの端 `end` の ReadFile (`reading`) か WriteFile。転送量は呼び出し元が 0 に、`area` の Internal は STATUS_PENDING にしてある。
///
/// # 契約
/// - 拒む: [`start`] と [`notice::placed`] の拒むもの
/// - 後: 違う端は ERROR_ACCESS_DENIED、イベントでないハンドルは ERROR_INVALID_HANDLE、OVERLAPPED の扱えない位置は ERROR_INVALID_PARAMETER、読む端の無い書き込みは ERROR_NO_DATA、触れないバッファはその誤りで FALSE。他は [`start`] の返事 (位置は見ない) @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
/// - 順序: 端 → 読む先のバッファ → イベント → 位置 → 読む端の有無 → 書く中身
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, EndKey, bool, (Va, u32), Va, Option<Area>) -> Result<Reply, End>)]
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, reading: bool, (buffer, len): (Va, u32), count: Va, area: Option<Area>) -> Result<Reply, End> {
    if !ctx.dll().pipes.rights(end)?.has(if reading { Rights::READ } else { Rights::WRITE }) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if reading && let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Touch::Out), FALSE);
    }
    let notice = match notice::placed(ctx, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return start(ctx, end, Work::Read(host_len(len)), Outs::Read { buffer, count }, notice);
    }
    if ctx.dll().pipes.joined(end).is_some_and(|(_, _, pipe)| pipe.link.stage() == Stage::Closing) {
        return ctx.fail(NO_DATA, FALSE);
    }
    // 非同期の端の合図は、書く中身を読めなくても下りる (guest/npasync.golden の buffer.write)。
    if notice.is_some() {
        later::issued(ctx, end)?;
    }
    let bytes = match abi::read_vec(ctx.process(), ctx.env(), buffer, host_len(len)).or_fault()? {
        Ok(bytes) => bytes,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Touch::Caught), FALSE),
    };
    start(ctx, end, Work::Write(bytes), Outs::Write { count }, notice)
}

/// パイプの端 `end` の FlushFileBuffers。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 書く端なら、書いたものが全て読まれるまで待って TRUE (待つ間に読む端が閉じれば ERROR_BROKEN_PIPE で FALSE)。読む端は ERROR_ACCESS_DENIED で FALSE @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, EndKey) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey) -> Result<Reply, End> {
    if !ctx.dll().pipes.rights(end)?.has(Rights::WRITE) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Flush, Outs::Nothing, None)
}

/// パイプの端のハンドルを閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 最後のハンドルなら端を閉じ、相手の端で待つ呼び出しを済ませ、両方の端が無くなればつながりを忘れる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 端を閉じた後で起こす途中で止まる
pub(in crate::win) fn close(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, end: EndKey) -> Result<(), End> {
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
