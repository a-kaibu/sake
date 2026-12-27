//! 端への頼みと閉じることと、問い合わせの答え。

use kome::{ObjectId, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;

use crate::ports::Binding;
use crate::sync::EndKey;
use crate::wait::handles::Ends;

use super::super::info::{self, Made};
use super::super::link::{Done, Mode, Side, Ticket, Work};
use super::types::{Asked, Asker, Family, Lamp, Later, LinkKey, Quiet, Which};
use super::{Pipes, short};

/// 頼んだ呼び出し。
pub enum Asking {
    /// つながりと印。
    Asked(LinkKey, Ticket),
    /// つながりから外れた端の答え。
    Cut(Done),
}

impl<N> Pipes<N> {
    /// 端 `end` の呼び出し `work` を頼む。
    ///
    /// # 契約
    /// - 後: つながっていれば頼み (答えは [`advance`] が渡す)、サーバーが切った端なら [`super::super::link::cut`] の答えを返す @test(sake::guests npstate::the_default_host_matches_windows)
    pub fn ask(&mut self, end: EndKey, asker: Asker, work: Work) -> Asking {
        let Some((key, side, _)) = self.joined(end) else { return Asking::Cut(super::super::link::cut(&work)) };
        let ticket = Ticket(self.ticket);
        self.ticket = self.ticket.wrapping_add(1);
        self.askers.insert(ticket, asker);
        if let Some(pipe) = self.links.get_mut(&key) {
            pipe.link.submit(side, ticket, work);
        }
        Asking::Asked(key, ticket)
    }

    /// 標準入力に `bytes` を足して、そのつながりを返す。
    ///
    /// # 契約
    /// - 拒む: 書く側を持つ標準入力が無ければ `None`
    /// - 後: 足した分が読み手を待つ @test(the_input_reaches_its_reader)
    pub fn fed(&mut self, bytes: &[u8]) -> Option<LinkKey> {
        let key = self.input?;
        self.links.get_mut(&key)?.link.feed(bytes);
        Some(key)
    }

    /// 標準入力の書く側を閉じて、そのつながりを返す。
    ///
    /// # 契約
    /// - 拒む: 書く側を持つ標準入力が無ければ `None`
    /// - 後: もう一度呼ぶと `None` @test(the_input_reaches_its_reader)
    pub fn input_closed(&mut self) -> Option<LinkKey> {
        let key = self.input.take()?;
        self.links.get_mut(&key)?.link.close(Side::Client);
        Some(key)
    }

    /// 端 `end` のハンドルを一つ閉じる。最後のハンドルなら端を閉じ、答えを配るつながりを返す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ内部の不変条件の違反
    /// - 後: 最後のハンドルなら端は無くなり、相手の端で待つ呼び出しが済む。手放す合図を添える @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 端を外した後で、指すパイプの無いことが分かる
    pub fn closed(&mut self, end: EndKey) -> Result<(Option<LinkKey>, Option<Lamp>), Broken> {
        let joined = self.joined(end).map(|(key, side, _)| (key, side));
        let open = self.ends.get_mut(&end).ok_or(Broken::State("閉じるハンドルの指すパイプの端が無い"))?;
        open.handles = open.handles.saturating_sub(1);
        if open.handles > 0 {
            return Ok((None, None));
        }
        let lamp = open.lamp;
        self.ends.remove(&end);
        let Some((key, side)) = joined else { return Ok((None, lamp)) };
        let pipe = self.links.get_mut(&key).ok_or(Broken::State("端の指すパイプが無い"))?;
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
    pub fn told(&self, end: EndKey, mode: Mode, asked: Asked) -> Result<[(u32, u32); 4], Broken> {
        let (_, side, pipe) = self.joined(end).ok_or(Broken::State("問い合わせた端のつながりが無い"))?;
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
    pub(super) fn instances(&self, family: Family) -> Result<u32, Broken> {
        short(self.links.values().filter(|pipe| pipe.served && pipe.family.number == family.number).count())
    }

    /// `thread` の非同期の要求がある端と、頼んだプロセス。
    ///
    /// # 契約
    /// - 後: 端ごとに一つ @test(sake::guests npasync::the_default_host_matches_windows)
    #[must_use]
    pub fn requested(&self, thread: ThreadId) -> BTreeSet<(EndKey, ProcessId)> {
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
    pub fn forget(&mut self, thread: ThreadId) -> Vec<LinkKey> {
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

impl<N> Pipes<N> {
    /// 端 `end` の結んだポートと、消した知らせ。
    ///
    /// # 契約
    /// - 後: 開いていなければどちらも無し @test(sake::guests npport::the_default_host_matches_windows)
    pub fn noticed(&self, end: EndKey) -> (Option<Binding>, Quiet) {
        self.ends.get(&end).map(|open| (open.bound, open.quiet)).absent_with(Absent::NotFound, Default::default)
    }

    /// 端 `end` の、`process` の済んでいない要求のうち `which` のものを外して返す。
    ///
    /// # 契約
    /// - 後: 返した要求は頼み手の表にも、つながりの待ちにも残らない。頼んだ順 @test(sake::guests npasync::the_default_host_matches_windows)
    pub fn withdraw(&mut self, end: EndKey, process: ProcessId, which: Which) -> Vec<(ProcessId, Later)> {
        let wanted = |asker: &Asker| {
            asker.process == process
                && asker.later.is_some_and(|later| {
                    later.end == end
                        && match which {
                            Which::Thread(thread) => asker.thread == thread,
                            Which::Overlapped(at) => later.notice.base == at,
                            Which::All => true,
                        }
                })
        };
        let mut chosen = Vec::new();
        for (ticket, asker) in &self.askers {
            if wanted(asker) {
                chosen.push(*ticket);
            }
        }
        let mut gone = Vec::new();
        for ticket in chosen {
            let Some(asker) = self.askers.remove(&ticket) else { continue };
            let Some(later) = asker.later else { continue };
            if let Some(pipe) = self.links.get_mut(&later.link) {
                pipe.link.cancel(ticket);
            }
            gone.push((asker.process, later));
        }
        gone
    }
}

impl<N> Ends for Pipes<N> {
    fn lamp_of(&self, end: EndKey, process: ProcessId) -> Option<ObjectId> {
        self.waited(end, process)
    }
}
