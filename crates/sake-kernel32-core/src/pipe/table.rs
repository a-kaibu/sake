//! システムに一つのパイプの表。端とつながりを持ち、呼び出しの頼みを受けて [`super::link`] に渡す。進めて起こすのは
//! 呼ぶ側 (kome の合図が要る)。

mod asking;
mod names;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub mod types;

use kome::{ObjectId, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

pub use self::asking::Asking;
pub use self::names::{Waiter, Waiters};
use self::types::{Asker, Family, Lamp, LinkKey, Open, Pipe};

use crate::error::WinError;
use self::types::Quiet;
use crate::ports::{Packet, PortKey};
use crate::sync::EndKey;

use super::codes::PIPE_NOT_CONNECTED;
use super::info::DEFAULT_ROOM;
use super::link::{Done, Link, Side, Ticket};
use super::rights::Rights;

/// 開いているパイプと、待っているスレッドの済んだ答え (システム全体)。
#[derive(Debug, Save)]
pub struct Pipes<N> {
    /// 開いている端。
    pub ends: BTreeMap<EndKey, Open>,
    /// つながり (作った順)。
    pub links: BTreeMap<LinkKey, Pipe<N>>,
    /// 次の端・つながり・集まりの番号。
    pub next: u32,
    /// 次の呼び出しの印。
    pub ticket: u64,
    /// 済んでいない呼び出しを頼んだスレッド。
    pub askers: BTreeMap<Ticket, Asker>,
    /// 起こしたスレッドが受け取る答え。
    pub done: BTreeMap<ThreadId, Done>,
    /// 名前のパイプの空きを待つスレッド。
    pub waiters: Waiters<N>,
    /// 休んでいるプロセスの完了ポートへ届ける知らせ。呼び出しの終わりに届けて空にする。
    pub outbox: Vec<(ProcessId, PortKey, Packet)>,
    /// 外から書く標準入力のつながり (書く側を閉じたら `None`)。
    pub input: Option<LinkKey>,
}

impl<N> Default for Pipes<N> {
    fn default() -> Self {
        Self { ends: BTreeMap::new(), links: BTreeMap::new(), next: 0, ticket: 0, askers: BTreeMap::new(), done: BTreeMap::new(), waiters: Waiters::default(), outbox: Vec::new(), input: None }
    }
}

impl<N> Pipes<N> {
    /// 休んでいるプロセスへ届ける知らせを取り出す。
    ///
    /// # 契約
    /// - 後: 積んだ順の知らせを返し、空にする @test(sake::guests npchild::the_default_host_matches_windows)
    pub fn take_outbox(&mut self) -> Vec<(ProcessId, PortKey, Packet)> {
        core::mem::take(&mut self.outbox)
    }

    /// 使っていない番号。
    ///
    /// # 契約
    /// - 後: 前に渡した番号と違う (一巡するまで) @test(sake::guests pipe::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Pipes, Link, Family, Option<N>, [u32; 2], (Rights, Option<Lamp>)) -> EndKey)]
    pub fn serve(&mut self, link: Link, family: Family, name: Option<N>, sizes: [u32; 2], (rights, lamp): (Rights, Option<Lamp>)) -> EndKey {
        let key = LinkKey::new(self.fresh());
        self.links.insert(key, Pipe { link, name, family, sizes, served: true, client: None, maker: None, caller: None });
        self.open(key, Side::Server, rights, lamp)
    }

    /// つながり `link` の `side` の端を足す。
    ///
    /// # 契約
    /// - 後: 権利 `rights`・位置 0 の端がある。ハンドルの数は 1 @test(sake::guests npstate::the_default_host_matches_windows)
    fn open(&mut self, link: LinkKey, side: Side, rights: Rights, lamp: Option<Lamp>) -> EndKey {
        let end = EndKey::new(self.fresh());
        self.ends.insert(end, Open { link, side, rights, handles: 1, at: 0, lamp, bound: None, quiet: Quiet::default() });
        end
    }

    /// 端 `end` を開いたプロセスの番号 `process` を覚える。
    ///
    /// # 契約
    /// - 後: サーバーの端なら作ったプロセス、クライアントの端ならつないだプロセス。端が無ければ何もしない @test(sake::guests procmisc::the_default_host_matches_windows)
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
    #[flux_rs::spec(fn(&mut Pipes, &[u8]) -> EndKey)]
    pub fn finished_input(&mut self, bytes: &[u8]) -> EndKey {
        let family = self.nameless();
        self.serve(Link::ended(bytes), family, None, [DEFAULT_ROOM; 2], (Rights::READ_END, None))
    }

    /// 書く側を外 (`Session`) が持つパイプの読む端 (後から書く標準入力)。
    ///
    /// # 契約
    /// - 後: 読む端は [`feed_input`] で書くまで読みを待たせる @test(a_session_reads_input_as_it_is_fed)
    pub fn open_input(&mut self) -> EndKey {
        let family = self.nameless();
        let key = LinkKey::new(self.fresh());
        self.links.insert(key, Pipe { link: Link::opened(), name: None, family, sizes: [DEFAULT_ROOM; 2], served: true, client: None, maker: None, caller: None });
        self.input = Some(key);
        self.open(key, Side::Server, Rights::READ_END, None)
    }

    /// 後から書く標準入力で、ゲストがまだ読んでいないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてある長さ。開いていなければ 0 @test(a_session_reads_input_as_it_is_fed)
    #[must_use]
    pub fn input_unread(&self) -> usize {
        self.input.and_then(|key| self.links.get(&key)).map(|pipe| pipe.link.unread()).absent(Absent::Unset, 0)
    }

    /// 名前の無いパイプの作り。
    ///
    /// # 契約
    /// - 後: バイトのパイプで、一つだけの集まり @test(sake::guests pipe::the_default_host_matches_windows)
    pub const fn nameless(&mut self) -> Family {
        Family { number: self.fresh(), message: false, local: false, inward: true, outward: false, most: 1, patience: 0 }
    }

    /// 端 `end` の権利。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ内部の不変条件の違反
    /// - 後: 開いたときに得た権利 @test(sake::guests npstate::the_default_host_matches_windows)
    pub fn rights(&self, end: EndKey) -> Result<Rights, Broken> {
        Ok(self.ends.get(&end).ok_or(Broken::State("ハンドルの指すパイプの端が無い"))?.rights)
    }

    /// 端 `end` のつながり。サーバーが切って外れた端なら `None`。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、つながりから外れていれば `None`
    /// - 後: 端の指すつながりと、どちらの端か @test(sake::guests npstate::the_default_host_matches_windows)
    #[must_use]
    pub fn joined(&self, end: EndKey) -> Option<(LinkKey, Side, &Pipe<N>)> {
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
    #[must_use]
    pub fn waited(&self, end: EndKey, process: ProcessId) -> Option<ObjectId> {
        if self.busy(end) { None } else { self.lamp(end)?.held_by(process) }
    }

    /// `end` の端の位置と、長さに見える数 (読まれていないバイトの数)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None` (メモリにある量は 64 ビットに収まる)
    /// - 後: 端の位置と、その端が読めるバイトの数。サーバーが切った端の数は ERROR_PIPE_NOT_CONNECTED @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests npopen::the_default_host_matches_windows)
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
    #[must_use]
    pub fn number(&self, end: EndKey) -> Option<u64> {
        Some(self.ends.get(&end)?.link.number())
    }

    /// `end` の端の位置を `position` にする。
    ///
    /// # 契約
    /// - 後: 開いていれば、その端の位置だけが変わる @test(sake::guests nuldevice::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Pipes, EndKey, u64))]
    pub fn seek(&mut self, end: EndKey, position: u64) {
        if let Some(open) = self.ends.get_mut(&end) {
            open.at = position;
        }
    }
}

/// パイプの量を、ゲストに見せる 32 ビットの数にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反
/// - 後: 同じ数 @test(sake::guests pipe::the_default_host_matches_windows)
pub fn short(len: usize) -> Result<u32, Broken> {
    u32::try_from(len).map_err(|_| Broken::State("32 ビットに収まらないパイプの量"))
}
