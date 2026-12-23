//! 開いたファイルとパイプと記述子の表。
//!
//! 位置・向き・状態の旗は、開いたもの (open file description) が持ち、`dup` した記述子が分け合う。`exec` で閉じるかだけを
//! 記述子が持つ。

use std::collections::{BTreeMap, VecDeque};

use crate::tree::NodeId;
use crate::{Answer, Failure, Refusal};

/// 開いた向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読むだけ。
    Read,
    /// 書くだけ。
    Write,
    /// 読み書き。
    ReadWrite,
}

impl Access {
    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読めれば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn reads(self) -> bool {
        matches!(self, Access::Read | Access::ReadWrite)
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書ければ真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Access::Write | Access::ReadWrite)
    }
}

/// 開いた後でも変えられる状態の旗の集まり。ビットは OS の番号ではない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status(u8);

impl Status {
    /// 旗が無い。
    pub const NONE: Status = Status(0);
    /// 待たない (`O_NONBLOCK`)。
    pub const NONBLOCK: Status = Status(1);
    /// 終わりへ書く (`O_APPEND`)。
    pub const APPEND: Status = Status(2);
    /// 用意ができれば知らせる (`O_ASYNC`)。
    pub const ASYNC: Status = Status(4);
    /// 書けば記憶まで届ける (`O_SYNC`)。
    pub const SYNC: Status = Status(8);
    /// 内容だけを記憶まで届ける (`O_DSYNC`)。
    pub const DATA_SYNC: Status = Status(16);

    /// 両方の旗の集まり。
    ///
    /// # 契約
    /// - 後: どちらかにある旗の全て @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn with(self, other: Status) -> Status {
        Status(self.0 | other.0)
    }

    /// `other` の旗の全てを持つか。
    ///
    /// # 契約
    /// - 後: 全て持てば真 @test(every_case_answers_as_macos_did)
    #[must_use]
    pub const fn has(self, other: Status) -> bool {
        self.0 & other.0 == other.0
    }
}

/// 開いたものの向きと状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 開いた向き。
    pub access: Access,
    /// 状態の旗。
    pub status: Status,
    /// 書いたか、開くときに切り詰めたか (macOS は `F_GETFL` で見せる)。
    pub written: bool,
}

/// 開いたものの指す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// 木の中のもの。
    Node(NodeId),
    /// パイプの読む側。
    PipeRead(u64),
    /// パイプの書く側。
    PipeWrite(u64),
    /// 端末などの外の口。番号は OS の層が付ける。
    Outside(u32),
}

/// 開いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Description {
    pub(crate) target: Target,
    /// 次に読み書きする位置。負にならない。
    pub(crate) offset: i64,
    pub(crate) opened: Opened,
    /// 分け合う記述子の数。
    holders: usize,
}

/// 記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Descriptor {
    description: u64,
    close_on_exec: bool,
}

/// パイプ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pipe {
    waiting: VecDeque<u8>,
    /// 読む側の、開いたものがあるか。
    read: bool,
    /// 書く側の、開いたものがあるか。
    write: bool,
}

/// 開いたものの全ての表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Table {
    descriptions: BTreeMap<u64, Description>,
    descriptors: BTreeMap<i32, Descriptor>,
    pipes: BTreeMap<u64, Pipe>,
    next: u64,
    limit: i32,
}

/// 記述子が指していない番号。
const BAD: Failure = Failure::Refused(Refusal::BadDescriptor);

impl Table {
    /// 開いたものの無い表。
    ///
    /// # 契約
    /// - 後: 記述子は無く、`limit` 個まで開ける
    ///
    /// 篩型で絞らない: 上限はどの値でも (0 以下なら一つも開けない)
    #[flux_rs::spec(fn(i32) -> Self)]
    pub(crate) const fn new(limit: i32) -> Table {
        Table { descriptions: BTreeMap::new(), descriptors: BTreeMap::new(), pipes: BTreeMap::new(), next: 0, limit }
    }

    /// 記述子の番号の上限か (その番号は使えない)。
    ///
    /// # 契約
    /// - 後: 0 以上で上限より小さければ真
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> bool)]
    pub(crate) const fn is_number(&self, fd: i32) -> bool {
        0 <= fd && fd < self.limit
    }

    /// `from` 以上の、空いている最も小さい番号。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `Refusal::TooManyOpen`
    /// - 後: 空いている最も小さい番号
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Result<i32, Failure>)]
    pub(crate) fn lowest(&self, from: i32) -> Answer<i32> {
        (from.max(0)..self.limit).find(|fd| !self.descriptors.contains_key(fd)).ok_or(Failure::Refused(Refusal::TooManyOpen))
    }

    /// 使っていない番号 (開いたものかパイプ)。
    ///
    /// # 契約
    /// - 拒む: 使い切れば内部の食い違い
    /// - 後: まだ使っていない番号
    /// - 変える: self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, Failure>)]
    fn fresh(&mut self) -> Answer<u64> {
        let id = self.next;
        self.next = id.checked_add(1).ok_or(Failure::Broken("番号を使い切った"))?;
        Ok(id)
    }

    /// 空いている記述子 `fd` に `target` を開く。
    ///
    /// # 契約
    /// - 前: `fd` は空いていて、上限より小さい @caller
    /// - 拒む: 番号を使い切れば内部の食い違い
    /// - 後: `fd` が新しく開いたものを指し、位置は 0
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, Target, Opened, bool) -> Result<(), Failure>)]
    pub(crate) fn open(&mut self, fd: i32, target: Target, opened: Opened, close_on_exec: bool) -> Answer<()> {
        let description = self.fresh()?;
        self.descriptions.insert(description, Description { target, offset: 0, opened, holders: 1 });
        self.descriptors.insert(fd, Descriptor { description, close_on_exec });
        Ok(())
    }

    /// 記述子。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 番号の記述子
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Result<Descriptor, Failure>)]
    fn descriptor(&self, fd: i32) -> Answer<Descriptor> {
        self.descriptors.get(&fd).copied().ok_or(BAD)
    }

    /// 記述子の指す、開いたもの。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 開いたものの写し
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Result<Description, Failure>)]
    pub(crate) fn description(&self, fd: i32) -> Answer<Description> {
        let id = self.descriptor(fd)?.description;
        self.descriptions.get(&id).copied().ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 記述子の指す、開いたものを変えるために借りる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 開いたもの
    /// - 変える: self.descriptions
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<&mut Description, Failure>)]
    pub(crate) fn description_mut(&mut self, fd: i32) -> Answer<&mut Description> {
        let id = self.descriptor(fd)?.description;
        self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))
    }

    /// 記述子を閉じる。最後の一つなら、開いたものが無くなる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 番号は空く。開いたものが無くなれば、その指す先を返す
    /// - 変える: self
    /// - 失敗: 変えうる self — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<Option<Target>, Failure>)]
    pub(crate) fn close(&mut self, fd: i32) -> Answer<Option<Target>> {
        let id = self.descriptors.remove(&fd).ok_or(BAD)?.description;
        let description = self.descriptions.get_mut(&id).ok_or(Failure::Broken("記述子の指すものが無い"))?;
        description.holders = description.holders.checked_sub(1).ok_or(Failure::Broken("記述子の数が足りない"))?;
        if description.holders != 0 {
            return Ok(None);
        }
        let target = description.target;
        self.descriptions.remove(&id);
        self.leave(target);
        Ok(Some(target))
    }

    /// パイプの片側が無くなったことを記す。両側が無くなればパイプを放す。
    ///
    /// # 契約
    /// - 後: パイプならその側は開いていない。両側が閉じればパイプは無い
    /// - 変える: self.pipes
    fn leave(&mut self, target: Target) {
        let (Target::PipeRead(id) | Target::PipeWrite(id)) = target else { return };
        if let Some(pipe) = self.pipes.get_mut(&id) {
            match target {
                Target::PipeRead(_) => pipe.read = false,
                Target::PipeWrite(_) => pipe.write = false,
                Target::Node(_) | Target::Outside(_) => {}
            }
        }
        self.pipes.retain(|_, pipe| pipe.read || pipe.write);
    }

    /// 空いている番号 `to` で、`fd` の開いたものを分け合う。
    ///
    /// # 契約
    /// - 前: `to` は空いていて、上限より小さい @caller
    /// - 拒む: `fd` が開いていなければ `Refusal::BadDescriptor`
    /// - 後: `to` が `fd` と同じ開いたものを指す
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn share(&mut self, fd: i32, to: i32, close_on_exec: bool) -> Answer<()> {
        let id = self.descriptor(fd)?.description;
        let description = self.description_mut(fd)?;
        description.holders = description.holders.saturating_add(1);
        self.descriptors.insert(to, Descriptor { description: id, close_on_exec });
        Ok(())
    }

    /// 番号が開いているか。
    ///
    /// # 契約
    /// - 後: 開いていれば真
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> bool)]
    pub(crate) fn is_open(&self, fd: i32) -> bool {
        self.descriptors.contains_key(&fd)
    }

    /// `exec` で閉じるか。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 閉じるなら真
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, i32) -> Result<bool, Failure>)]
    pub(crate) fn closes_on_exec(&self, fd: i32) -> Answer<bool> {
        Ok(self.descriptor(fd)?.close_on_exec)
    }

    /// `exec` で閉じるかを決める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: `exec` で閉じるかは `close`
    /// - 変える: self.descriptors
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, i32, bool) -> Result<(), Failure>)]
    pub(crate) fn set_close_on_exec(&mut self, fd: i32, close: bool) -> Answer<()> {
        self.descriptors.get_mut(&fd).ok_or(BAD)?.close_on_exec = close;
        Ok(())
    }

    /// パイプを作り、読む側と書く側を開く。
    ///
    /// # 契約
    /// - 拒む: 記述子が二つ空いていなければ `Refusal::TooManyOpen`
    /// - 後: 読む側と書く側の番号。どちらも空いている最も小さいもの
    /// - 変える: self
    /// - 失敗: 変えうる self — 内部の食い違いのときだけ
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Result<(i32, i32), Failure>)]
    pub(crate) fn pipe(&mut self) -> Answer<(i32, i32)> {
        let read = self.lowest(0)?;
        let write = self.lowest(read.saturating_add(1))?;
        let id = self.fresh()?;
        self.pipes.insert(id, Pipe { waiting: VecDeque::new(), read: true, write: true });
        let opened = |access| Opened { access, status: Status::NONE, written: false };
        self.open(read, Target::PipeRead(id), opened(Access::Read), false)?;
        self.open(write, Target::PipeWrite(id), opened(Access::Write), false)?;
        Ok((read, write))
    }

    /// パイプに入っているバイト数。
    ///
    /// # 契約
    /// - 拒む: パイプが無ければ内部の食い違い
    /// - 後: バイト数
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&Self, u64) -> Result<usize, Failure>)]
    pub(crate) fn waiting(&self, id: u64) -> Answer<usize> {
        Ok(self.pipes.get(&id).ok_or(Failure::Broken("パイプが無い"))?.waiting.len())
    }

    /// パイプから読む。
    ///
    /// # 契約
    /// - 拒む: 空で、書く側が開いていて、長さが 0 でなければ `Refusal::WouldBlock`
    /// - 後: 読んだ長さ。空で書く側が無ければ 0
    /// - 変える: self.pipes, out
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, Failure>)]
    pub(crate) fn take(&mut self, id: u64, out: &mut [u8]) -> Answer<usize> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if pipe.waiting.is_empty() && pipe.write && !out.is_empty() {
            return Err(Refusal::WouldBlock.into());
        }
        let count = pipe.waiting.len().min(out.len());
        for (to, from) in out.iter_mut().zip(pipe.waiting.drain(..count)) {
            *to = from;
        }
        Ok(count)
    }

    /// パイプへ書く。
    ///
    /// # 契約
    /// - 拒む: 読む側が無いか、入れ物が `max` を超えれば、確かめていない使い方として止める
    /// - 後: `data` の全てが後ろに入る
    /// - 変える: self.pipes
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と大きさはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, &[u8], usize) -> Result<(), Failure>)]
    pub(crate) fn give(&mut self, id: u64, data: &[u8], max: usize) -> Answer<()> {
        let pipe = self.pipes.get_mut(&id).ok_or(Failure::Broken("パイプが無い"))?;
        if !pipe.read {
            return Err(Failure::Unmeasured(crate::Case::NoReader));
        }
        if pipe.waiting.len().saturating_add(data.len()) > max {
            return Err(Failure::Unmeasured(crate::Case::FullPipe));
        }
        pipe.waiting.extend(data);
        Ok(())
    }

    /// 表が互いに合っているかを確かめ、木の中の使っているものを返す。
    ///
    /// # 契約
    /// - 拒む: 合わない所があれば `Failure::Broken`
    /// - 後: 開いたもの一つにつき一つずつの、木の中の番号
    pub(crate) fn audit(&self) -> Answer<Vec<NodeId>> {
        let mut nodes = Vec::new();
        for (id, description) in &self.descriptions {
            let holders = self.descriptors.values().filter(|descriptor| descriptor.description == *id).count();
            if holders == 0 || holders != description.holders || description.offset < 0 {
                return Err(Failure::Broken("開いたものの、記述子の数か位置"));
            }
            if let Target::Node(node) = description.target {
                nodes.push(node);
            }
        }
        for (id, pipe) in &self.pipes {
            let open = |target| self.descriptions.values().any(|description| description.target == target);
            if (pipe.read, pipe.write) != (open(Target::PipeRead(*id)), open(Target::PipeWrite(*id))) || !(pipe.read || pipe.write) {
                return Err(Failure::Broken("パイプの両側の開き方"));
            }
        }
        let known = self.descriptors.iter().all(|(fd, descriptor)| self.is_number(*fd) && self.descriptions.contains_key(&descriptor.description));
        if known { Ok(nodes) } else { Err(Failure::Broken("記述子の番号か、指すもの")) }
    }
}
