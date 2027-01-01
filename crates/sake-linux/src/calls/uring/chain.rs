//! 連ねた要求: 受け付けで鎖にまとめ、前の要求の答えが出てから次を行う。
//!
//! Linux と同じく、後ろの要求は受け付けを全て終えてから、鎖の段ごとの順に行う。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Buffer, Completion, Expect, Operation, Schedule, Sending, Verdict, broken};
use sake_process::abort::Abort;

use super::perform::{Performed, negative};
use super::state::{Instance, Window};
use crate::calls::{Failure, Service};
use crate::end::{Case, Signal, state};
use crate::errno::Errno;
use crate::input::Input;

/// 受け付けた要求の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Link {
    /// 行うこと。
    pub(super) verdict: Verdict,
    /// 時間切れの時刻と付け直す時刻。Linux と同じく受け付けで読む。
    pub(super) schedule: Option<Schedule>,
    /// 次は、これが失敗しても行う。
    pub(super) hard: bool,
}

/// 行っている要求の後ろに残る鎖。
#[derive(Debug)]
pub(super) struct Chain {
    /// 残りの要求。
    pub(super) rest: Vec<Link>,
    expect: Expect,
    hard: bool,
    /// 行っている要求は成功の答えを置かない。失敗すれば、取り消す後ろの答えも置かない。
    silent: bool,
    /// 受け付けたスレッド。
    pub(super) thread: u32,
}

/// 鎖の次にすること。
#[derive(Debug)]
pub(super) enum Step {
    /// `thread` が残りを行う。
    Run {
        /// 残りの要求。
        links: Vec<Link>,
        /// 受け付けたスレッド。
        thread: u32,
    },
    /// 答えを置く。
    Post(Vec<Completion>),
}

/// 答えと、行う要求の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tag {
    /// 答えに付ける値。
    pub(super) user_data: u64,
    /// 成功の答えを置かない。
    pub(super) quiet: bool,
    /// 答えで進む鎖。
    pub(super) chain: Option<u64>,
}

impl Tag {
    /// `result` と `flags` の答え。
    pub(super) const fn answer(self, result: i32, flags: u32) -> Completion {
        Completion { user_data: self.user_data, result, flags, chain: self.chain, hidden: self.quiet && result >= 0 }
    }
}

/// 一つの要求を行った結果。
#[derive(Debug, Default)]
pub(super) struct Issued {
    /// すぐに出た答え。
    pub(super) completion: Option<Completion>,
    /// その後に置く答え。
    pub(super) later: Vec<Completion>,
    /// 送ったシグナルがプロセスを終わらせる。
    pub(super) killed: Option<Signal>,
}

/// 受け付けに失敗した要求。
const fn refusal(link: &Link) -> Option<i32> {
    match link.verdict {
        Verdict::Refused(completion) => Some(completion.result),
        Verdict::Done { .. } | Verdict::Perform { .. } | Verdict::Unheld(_) => None,
    }
}

/// 要求の `user_data` と、成功の答えを置かないか。
const fn tagged(verdict: &Verdict) -> (u64, bool) {
    match *verdict {
        Verdict::Done { completion, quiet } => (completion.user_data, quiet),
        Verdict::Perform { user_data, quiet, .. } => (user_data, quiet),
        Verdict::Refused(completion) => (completion.user_data, false),
        Verdict::Unheld(_) => (0, false),
    }
}

/// 受け付けに失敗した要求のある鎖の、先頭の答えと、後で置く残りの答え。
pub(super) fn broken_chain(links: &[Link]) -> (Option<Completion>, Vec<Completion>) {
    let refused: Vec<Option<i32>> = links.iter().map(refusal).collect();
    // (先頭が成功の答えを置かない指定なら、取り消す後ろの答えは置かない)
    let silent = links.first().is_some_and(|head| tagged(&head.verdict).1);
    let mut answers = Vec::with_capacity(links.len());
    for (link, result) in links.iter().zip(broken(&refused)) {
        let hidden = silent && !answers.is_empty();
        answers.push(Completion { user_data: tagged(&link.verdict).0, result, flags: 0, chain: None, hidden });
    }
    let mut answers = answers.into_iter();
    (answers.next(), answers.collect())
}

impl Instance {
    /// 答え一つを置き、その答えで進む鎖を進める。置いたら `true`。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 鎖の次にすることを積んだ @test(uring::rings_link_requests_like_linux)
    pub(super) fn post<R: Region>(&mut self, window: &mut Window<'_, '_, R>, completion: Completion) -> Result<bool, Abort> {
        if !completion.hidden {
            self.ring.post(window, completion)?;
        }
        if let Some(chain) = completion.chain.and_then(|number| self.chains.remove(&number)) {
            self.advance(chain, completion.result);
        }
        Ok(!completion.hidden)
    }

    /// 行った要求の答え `result` の分だけ、鎖を進める。
    fn advance(&mut self, chain: Chain, result: i32) {
        let Chain { rest, expect, hard, silent, thread } = chain;
        if rest.is_empty() {
            return;
        }
        if hard || !expect.fails(result) {
            self.ready.push_back(Step::Run { links: rest, thread });
            return;
        }
        self.ready.push_back(Step::Post(canceled(&rest, silent)));
    }

    /// 次に置く答えのうち、取り消した鎖の分を置く。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 置くだけの段は残らない @test(uring::rings_link_requests_like_linux)
    pub(super) fn flush_posts<R: Region>(&mut self, window: &mut Window<'_, '_, R>) -> Result<(), Abort> {
        while matches!(self.ready.front(), Some(Step::Post(_))) {
            let Some(Step::Post(answers)) = self.ready.pop_front() else { break };
            self.publish(window, &answers, &[])?;
        }
        Ok(())
    }

    /// 終わったスレッドの鎖の残りは、取り消した答えにする。
    pub(super) fn abandon(&mut self, alive: &impl Fn(u32) -> bool) {
        for step in &mut self.ready {
            if let Step::Run { links, thread } = step
                && !alive(*thread)
            {
                *step = Step::Post(canceled(links, false));
            }
        }
    }

    /// 残りの鎖の要求が指す操作。
    pub(super) fn chained(&self) -> impl Iterator<Item = &Operation> {
        let waiting = self.chains.values().map(|chain| &chain.rest);
        let ready = self.ready.iter().filter_map(|step| match step {
            Step::Run { links, .. } => Some(links),
            Step::Post(_) => None,
        });
        waiting.chain(ready).flatten().filter_map(|link| match &link.verdict {
            Verdict::Perform { operation, .. } => Some(operation),
            Verdict::Done { .. } | Verdict::Refused(_) | Verdict::Unheld(_) => None,
        })
    }
}

/// 取り消した要求の答え。`silent` なら置かない。
fn canceled(links: &[Link], silent: bool) -> Vec<Completion> {
    links.iter().map(|link| Completion { user_data: tagged(&link.verdict).0, result: negative(Errno::Canceled), flags: 0, chain: None, hidden: silent }).collect()
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 鎖の先頭 `link` を行う。残り `rest` は、この答えが出てから行う。
    ///
    /// # 契約
    /// - 拒む: 持たない操作は扱わない使い方
    /// - 後: すぐに出た答えと後の答え。後で終わる要求は鎖の番号を持つ @test(uring::rings_link_requests_like_linux)
    pub(super) fn ring_link(&mut self, number: u64, link: Link, rest: Vec<Link>) -> Result<Issued, Failure> {
        let (user_data, quiet) = tagged(&link.verdict);
        let chain = if rest.is_empty() {
            None
        } else {
            let expect = self.ring_expect(&link.verdict)?;
            let thread = self.number;
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            instance.chain_number = instance.chain_number.saturating_add(1);
            let chain = instance.chain_number;
            instance.chains.insert(chain, Chain { rest, expect, hard: link.hard, silent: quiet, thread });
            Some(chain)
        };
        let tag = Tag { user_data, quiet, chain };
        Ok(match link.verdict {
            Verdict::Done { completion, .. } => Issued { completion: Some(tag.answer(completion.result, completion.flags)), ..Issued::default() },
            Verdict::Refused(completion) => Issued { completion: Some(Completion { chain, ..completion }), ..Issued::default() },
            Verdict::Unheld(opcode) => return Err(Failure::Unsupported(Case::RingOperation(opcode))),
            Verdict::Perform { operation, fixed, .. } => {
                let performed = if fixed { self.ring_fixed(number, operation, (tag, link.schedule))? } else { self.ring_perform(number, operation, (tag, link.schedule))? };
                match performed {
                    Performed::Done { result, flags, later, killed } => Issued { completion: Some(tag.answer(result, flags)), later, killed },
                    Performed::Refused(result) => Issued { completion: Some(tag.answer(result, 0)), ..Issued::default() },
                    Performed::Armed => Issued::default(),
                }
            }
        })
    }

    /// このスレッドの鎖の、行える段を順に行う。行ったものがあれば `true` と、終わらせるシグナル。
    ///
    /// # 契約
    /// - 拒む: 持たない操作は扱わない使い方。メモリやホストの障害はそのまま
    /// - 後: このスレッドの行える段は残らない @test(uring::rings_link_requests_like_linux)
    pub(super) fn ring_advance(&mut self) -> Result<(bool, Option<Signal>), Failure> {
        let thread = self.number;
        let (mut moved, mut killed) = (false, None);
        loop {
            let mut next = None;
            for (number, instance) in self.rings.instances_mut() {
                instance.flush_posts(&mut Window { space: &mut self.memory.space, number })?;
                let found = instance.ready.iter().position(|step| matches!(step, Step::Run { thread: owner, .. } if *owner == thread));
                if let Some(Step::Run { links, .. }) = found.and_then(|at| instance.ready.remove(at)) {
                    next = Some((number, links));
                    break;
                }
            }
            let Some((number, mut links)) = next else { return Ok((moved, killed)) };
            moved = true;
            if links.is_empty() {
                continue;
            }
            let link = links.remove(0);
            let issued = self.ring_link(number, link, links)?;
            killed = killed.or(issued.killed);
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            let mut window = Window { space: &mut self.memory.space, number };
            instance.publish(&mut window, issued.completion.as_slice(), &issued.later)?;
        }
    }

    /// 鎖の中の要求の、失敗とみなす答え。
    fn ring_expect(&mut self, verdict: &Verdict) -> Result<Expect, Failure> {
        let Verdict::Perform { operation, .. } = *verdict else { return Ok(Expect::Success) };
        Ok(match operation {
            Operation::Transfer { buffer: Buffer::One { length, .. } | Buffer::Fixed { length, .. } | Buffer::Pinned { length, .. }, .. } => Expect::Length(length.into()),
            Operation::Transfer { buffer: Buffer::Vector { address, count }, .. } => self.ring_total(address, count)?,
            Operation::Message { sending, address, length, manner, .. } if manner.wait_all => match sending {
                Sending::Send { .. } | Sending::Receive => Expect::Length(length.into()),
                Sending::SendMessage | Sending::ReceiveMessage => self.ring_message_total(address)?,
            },
            Operation::Sync { .. } => Expect::Sync,
            Operation::Timeout(request) => Expect::Timeout { expiry_succeeds: request.expiry_succeeds },
            Operation::Message { .. } | Operation::Close { .. } | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } => Expect::Success,
        })
    }

    /// `msghdr` の指す `iovec` の並びの長さの合計。
    fn ring_message_total(&mut self, address: u64) -> Result<Expect, Failure> {
        // (`msg_iov` と `msg_iovlen` は、3 語目と 4 語目)
        let word = u64::try_from(self.abi.word()).map_err(|_| state("語の長さ"))?;
        let bytes = self.read_all(address.saturating_add(word.saturating_mul(2)), self.abi.word().saturating_mul(2))?;
        let words = self.abi.decode(&bytes);
        let [vectors, count] = words.as_chunks::<2>().0.first().copied().ok_or(state("読んだ長さが違う"))?;
        // (数が 32bit に収まらない並びは、行うときに断られる)
        match u32::try_from(count) {
            Ok(count) => self.ring_total(vectors, count),
            Err(_) => Ok(Expect::Success),
        }
    }

    /// 流れのソケットから全てを受ける要求が、揃える長さ。他の要求は 0。
    pub(super) fn ring_goal(&mut self, operation: Operation, fd: i32) -> Result<u64, Failure> {
        let Operation::Message { sending, manner, .. } = operation else { return Ok(0) };
        if !manner.wait_all || !sending.receives() || self.datagrams(fd) {
            return Ok(0);
        }
        let expect = self.ring_expect(&Verdict::Perform { operation, user_data: 0, quiet: false, fixed: false })?;
        Ok(match expect {
            Expect::Length(length) => length,
            Expect::Success | Expect::Sync | Expect::Timeout { .. } => 0,
        })
    }

    /// `iovec` の並びの長さの合計。並びが使えなければ、行うときに断られる。
    fn ring_total(&mut self, address: u64, count: u32) -> Result<Expect, Failure> {
        match self.ranges(address, count) {
            Ok(pieces) => Ok(Expect::Length(pieces.iter().fold(0, |sum, (_, length)| sum.saturating_add(*length)))),
            Err(Failure::Errno(_)) => Ok(Expect::Success),
            Err(other) => Err(other),
        }
    }
}
