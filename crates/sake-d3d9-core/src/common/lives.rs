//! オブジェクトの参照と留めの数え方と、要らなくなったオブジェクトを消す順。
//!
//! 見せる参照が 0 でない間だけ、オブジェクトは持ち主の参照を一つ持つ ([`retain`] と [`release`])。他のオブジェクトの持つもの (据えた資源・
//! 装置の面) は、参照の数に現れない留め ([`pin`]) で残る。参照も留めも無くなると消える。
//!
//! ここは数と表だけを変え、ゲストのメモリには触れない。返す区画は [`Cleanup`] の値で受け取り、`sake-d3d9` が順に返す。

/// 見せる参照の数と、留めの数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// 見せる参照の数。
    pub refs: u32,
    /// 参照の数に現れない留めの数。
    pub pins: u32,
}

/// オブジェクトの、他のオブジェクトとのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// 持ち主は無い。
    Alone,
    /// 見せる参照が 0 でない間、参照を一つ持つ相手。
    Owned(u32),
    /// このオブジェクトを部分に持つ相手 (段の面のテクスチャ)。数えるのは相手の参照。
    Part(u32),
}

/// 表から外したオブジェクトの残したもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remains<Memory> {
    /// 留めていたオブジェクト。
    pub pinned: Vec<u32>,
    /// 部分のオブジェクト (段の面)。数を持たず、共に消える。
    pub parts: Vec<u32>,
    /// 中身の領域。
    pub memory: Option<Memory>,
    /// 参照を一つずつ持っていたオブジェクト (SetPrivateData)。
    pub referenced: Vec<u32>,
}

impl<Memory> Remains<Memory> {
    /// 何も残さない。
    ///
    /// # 契約
    /// - 後: 留めも部分も領域も参照も無い @test(crate::d3d8::held::tests::a_held_object_is_counted)
    #[must_use]
    pub const fn nothing() -> Self {
        Remains { pinned: Vec::new(), parts: Vec::new(), memory: None, referenced: Vec::new() }
    }
}

/// 番地から引くオブジェクトの表。
pub trait Objects {
    /// 中身の領域。
    type Memory;

    /// 番地 `this` のオブジェクトの数とつながり。
    fn life(&self, this: u32) -> Option<(Counts, Link)>;

    /// 番地 `this` のオブジェクトの数を `counts` にする。
    fn count(&mut self, this: u32, counts: Counts);

    /// 番地 `this` のオブジェクトを表から外す。他のオブジェクトの覚える `this` も忘れさせる。
    ///
    /// # Errors
    /// オブジェクトを消せなければ、その訳。
    fn take(&mut self, this: u32) -> Result<Remains<Self::Memory>, Refused>;
}

/// 数えられない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 表に無い番地。
    Missing,
    /// 数があふれる。
    Full,
    /// 留めていないオブジェクトの留めを外した。
    NotPinned,
    /// DC を貸したままの面が消える。
    Lent,
    /// 表のつじつまが合わない。
    Broken(&'static str),
}

/// ゲストに返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freed<Memory> {
    /// 中身の領域。
    Memory(Memory),
    /// COM の区画。
    Object(u32),
}

/// 消えたオブジェクトの、ゲストに返すものの並び。
#[must_use = "返さないとゲストのメモリが残る"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleanup<Memory>(Vec<Freed<Memory>>);

impl<Memory> Default for Cleanup<Memory> {
    fn default() -> Self {
        Cleanup(Vec::new())
    }
}

impl<Memory> Cleanup<Memory> {
    /// 返す順の並び。
    #[must_use]
    pub fn into_order(self) -> Vec<Freed<Memory>> {
        self.0
    }

    /// 返すものが無いか。
    ///
    /// # 契約
    /// - 後: 並びが空なら真 @test(crate::d3d8::bound::tests::a_dropped_object_is_handed_back)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `later` の並びを後ろに続ける。
    ///
    /// # 契約
    /// - 後: 自分の並びの後に `later` の並び @test(crate::d3d8::blocks::tests::a_block_holds_what_it_recorded)
    pub fn append(&mut self, later: Self) {
        self.0.extend(later.0);
    }
}

/// 消すときの、残りの仕事。
#[derive(Debug)]
enum Task<Memory> {
    /// 参照を一つ手放す。
    Release(u32),
    /// 留めを一つ外す。
    Unpin(u32),
    /// 表から外す。
    Destroy(u32),
    /// ゲストに返す。
    Free(Freed<Memory>),
}

/// オブジェクト `this` の数を持つオブジェクト。
///
/// # 契約
/// - 後: 部分ならそれを持つオブジェクト、他は `this` 自身 @test(tests::every_count_is_held_by_someone)
pub fn keeper<Table: Objects>(objects: &Table, this: u32) -> u32 {
    match objects.life(this) {
        Some((_, Link::Part(whole))) => whole,
        Some((_, Link::Alone | Link::Owned(_))) | None => this,
    }
}

/// `this` の数を持つオブジェクトの番地と、数と、つながり。
fn counted<Table: Objects>(objects: &Table, this: u32) -> Result<(u32, Counts, Link), Refused> {
    let kept = keeper(objects, this);
    let (counts, link) = objects.life(kept).ok_or(Refused::Missing)?;
    Ok((kept, counts, link))
}

/// `this` の参照を一つ増やし、増やした後の数を返す。
///
/// # 契約
/// - 拒む: 表に無ければ `Missing`、あふれれば `Full`
/// - 後: 参照が一つ増えた数。0 から 1 になれば持ち主の参照も増える @test(tests::every_count_is_held_by_someone)
///
/// # Errors
/// 上の拒む場合。
#[flux_rs::spec(fn(&mut Table, u32) -> Result<u32, Refused>)]
pub fn retain<Table: Objects>(objects: &mut Table, this: u32) -> Result<u32, Refused> {
    let (kept, counts, link) = counted(objects, this)?;
    let refs = counts.refs.checked_add(1).ok_or(Refused::Full)?;
    if let (0, Link::Owned(owner)) = (counts.refs, link) {
        let (held, _) = objects.life(owner).ok_or(Refused::Missing)?;
        objects.count(owner, Counts { refs: held.refs.checked_add(1).ok_or(Refused::Full)?, ..held });
    }
    objects.count(kept, Counts { refs, ..counts });
    Ok(refs)
}

/// `this` の参照を一つ手放し、手放した後の数と、消えたものを返す。
///
/// # 契約
/// - 拒む: 表に無ければ `Missing`、消せなければその訳
/// - 後: 参照が一つ減った数。0 になれば、留めが無ければ消え、その後で持ち主の参照を返す @test(tests::every_count_is_held_by_someone)
/// - 失敗: 変えうる objects — 幾つかを消した後で止まる
///
/// # Errors
/// 上の拒む場合。
#[flux_rs::spec(fn(&mut Table, u32) -> Result<(u32, Cleanup<Table::Memory>), Refused>)]
pub fn release<Table: Objects>(objects: &mut Table, this: u32) -> Result<(u32, Cleanup<Table::Memory>), Refused> {
    let mut tasks = Vec::new();
    let left = lower(objects, this, &mut tasks)?;
    Ok((left, finish(objects, tasks)?))
}

/// `this` を参照の数に現れずに留める。
///
/// # 契約
/// - 拒む: 表に無ければ `Missing`、あふれれば `Full`
/// - 後: 留めが一つ増えた @test(tests::every_count_is_held_by_someone)
///
/// # Errors
/// 上の拒む場合。
#[flux_rs::spec(fn(&mut Table, u32) -> Result<(), Refused>)]
pub fn pin<Table: Objects>(objects: &mut Table, this: u32) -> Result<(), Refused> {
    let (kept, counts, _) = counted(objects, this)?;
    objects.count(kept, Counts { pins: counts.pins.checked_add(1).ok_or(Refused::Full)?, ..counts });
    Ok(())
}

/// `this` の留めを一つ外し、消えたものを返す。
///
/// # 契約
/// - 拒む: 表に無ければ `Missing`、留めていなければ `NotPinned`、消せなければその訳
/// - 後: 留めが一つ減り、参照も留めも無ければ消えた @test(tests::every_count_is_held_by_someone)
/// - 失敗: 変えうる objects — 幾つかを消した後で止まる
///
/// # Errors
/// 上の拒む場合。
#[flux_rs::spec(fn(&mut Table, u32) -> Result<Cleanup<Table::Memory>, Refused>)]
pub fn unpin<Table: Objects>(objects: &mut Table, this: u32) -> Result<Cleanup<Table::Memory>, Refused> {
    let mut tasks = Vec::new();
    loosen(objects, this, &mut tasks)?;
    finish(objects, tasks)
}

/// `this` の参照の数だけを減らし、続けてすることを `tasks` に積む。
#[flux_rs::spec(fn(&mut Table, u32, &mut Vec<Task<Table::Memory>>) -> Result<u32, Refused>)]
fn lower<Table: Objects>(objects: &mut Table, this: u32, tasks: &mut Vec<Task<Table::Memory>>) -> Result<u32, Refused> {
    let (kept, counts, link) = counted(objects, this)?;
    let refs = counts.refs.saturating_sub(1);
    objects.count(kept, Counts { refs, ..counts });
    if refs == 0 {
        // 積んだ順の逆に行う: 消してから、持ち主の参照を返す。
        if let Link::Owned(owner) = link {
            tasks.push(Task::Release(owner));
        }
        if counts.pins == 0 {
            tasks.push(Task::Destroy(kept));
        }
    }
    Ok(refs)
}

/// `this` の留めの数だけを減らし、続けてすることを `tasks` に積む。
#[flux_rs::spec(fn(&mut Table, u32, &mut Vec<Task<Table::Memory>>) -> Result<(), Refused>)]
fn loosen<Table: Objects>(objects: &mut Table, this: u32, tasks: &mut Vec<Task<Table::Memory>>) -> Result<(), Refused> {
    let (kept, counts, _) = counted(objects, this)?;
    let pins = counts.pins.checked_sub(1).ok_or(Refused::NotPinned)?;
    objects.count(kept, Counts { pins, ..counts });
    if (counts.refs, pins) == (0, 0) {
        tasks.push(Task::Destroy(kept));
    }
    Ok(())
}

/// 積んだ仕事 `tasks` を後ろから全て行う。ゲストは持たせたデータで長い鎖を作れるので、呼び出しを重ねずに積む。
#[flux_rs::spec(fn(&mut Table, Vec<Task<Table::Memory>>) -> Result<Cleanup<Table::Memory>, Refused>)]
fn finish<Table: Objects>(objects: &mut Table, mut tasks: Vec<Task<Table::Memory>>) -> Result<Cleanup<Table::Memory>, Refused> {
    let mut freed = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Release(object) => {
                lower(objects, object, &mut tasks)?;
            }
            Task::Unpin(object) => loosen(objects, object, &mut tasks)?,
            Task::Free(given) => freed.push(given),
            Task::Destroy(object) => {
                let remains = objects.take(object)?;
                // 行う順は、留めを外す、部分を消す、中身を返す、持たせたものを手放す、区画を返す。
                tasks.push(Task::Free(Freed::Object(object)));
                tasks.extend(remains.referenced.into_iter().rev().map(Task::Release));
                tasks.extend(remains.memory.map(|memory| Task::Free(Freed::Memory(memory))));
                tasks.extend(remains.parts.into_iter().rev().map(Task::Destroy));
                tasks.extend(remains.pinned.into_iter().rev().map(Task::Unpin));
            }
        }
    }
    Ok(Cleanup(freed))
}

#[cfg(test)]
mod tests;
