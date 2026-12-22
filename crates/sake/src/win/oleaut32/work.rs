//! 途中でゲストの AddRef・Release を呼ぶ処理 (VARIANT と、放すものを持つ SAFEARRAY)。
//!
//! 処理は小さな手順 [`Op`] の積み重ね [`Work`] で、上から一つずつ進める ([`run`])。オブジェクトの関数を呼ぶ手順に来たら、残りの手順を持って
//! ゲストへ渡り、戻ったら続きから進む。手順が HRESULT で失敗すれば、残りのうち後始末 ([`Op::on_failure`]) だけを進めて、その HRESULT を返す。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::callback::Then;
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;

use super::answer::{S_OK, Stop, put};
use super::object::{Method, call};
use super::safearray::{Array, copy, elements, redim, release};
use super::{bstr, variant};

#[cfg(kani)]
mod proofs;

/// 処理の一つの手順。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    /// オブジェクトの AddRef (0 は何もしない)。
    Keep(u32),
    /// オブジェクトの Release (0 は何もしない)。
    Release(u32),
    /// BSTR を放す (NULL は何もしない)。
    FreeText(u32),
    /// 語を書く。
    Word {
        /// 書く番地。
        at: u32,
        /// 書く値。
        word: u32,
    },
    /// VARIANT の種類だけを書く。
    Kind {
        /// VARIANT の番地。
        at: u32,
        /// 種類。
        kind: u16,
    },
    /// VARIANT を空にする。
    Clear {
        /// VARIANT の番地。
        at: u32,
        /// 空にできない VARIANT を、断らずにそのまま残すか (配列を放すとき)。
        quiet: bool,
    },
    /// 空の VARIANT へ写す。
    Place {
        /// 行き先の VARIANT の番地。
        to: u32,
        /// 元の VARIANT の番地。
        from: u32,
    },
    /// 参照の先を、空の VARIANT へ写す。
    Follow {
        /// 行き先の VARIANT の番地。
        to: u32,
        /// 参照の種類と番地。
        from: variant::Reference,
        /// VARIANT の参照の先か (もう一度は辿らない)。
        nested: bool,
    },
    /// 配列の要素を順に進める。
    Elements(elements::Elements),
    /// 要素を放し終えた配列のデータを放し、`whole` なら記述も放す。
    Finish {
        /// 配列。
        array: Array,
        /// データのバイトの数。
        bytes: u32,
        /// 記述も放すか。
        whole: bool,
    },
    /// 減らす要素を放し終えた配列を作り直す。
    Resize(redim::Change),
    /// 番地 `out` へ、作り終えた配列を書く。
    Made {
        /// 作った配列。
        array: u32,
        /// 出力の番地。
        out: u32,
    },
    /// 作りかけの配列を放し、番地 `out` へ NULL を書く。
    Discard {
        /// 作りかけの配列。
        array: u32,
        /// 出力の番地。
        out: u32,
    },
    /// 配列の錠を一つ外す。
    Unlock(u32),
}

impl Op {
    /// 処理が失敗したときに、この手順の代わりに進める手順。
    ///
    /// # 契約
    /// - 拒む: 後始末の要らない手順なら `None`
    /// - 後: 錠は外し、作りかけの配列は放す @kani(oleaut_work_failure)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Option<Op>)]
    const fn on_failure(self) -> Option<Op> {
        match self {
            Op::Made { array, out } | Op::Discard { array, out } => Some(Op::Discard { array, out }),
            Op::Unlock(array) => Some(Op::Unlock(array)),
            Op::Keep(_)
            | Op::Release(_)
            | Op::FreeText(_)
            | Op::Word { .. }
            | Op::Kind { .. }
            | Op::Clear { .. }
            | Op::Place { .. }
            | Op::Follow { .. }
            | Op::Elements(_)
            | Op::Finish { .. }
            | Op::Resize(_) => None,
        }
    }
}

/// 残りの手順と、終わったときの答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// 呼ばれた API の名前。
    api: &'static str,
    /// 残りの手順。後ろから進める。
    ops: Vec<Op>,
    /// 全て進めたときの答え。
    answer: u32,
}

impl Work {
    /// `api` の空の処理。
    ///
    /// # 契約
    /// - 後: 手順は無く、答えは S_OK
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&str) -> Work)]
    pub(super) const fn new(api: &'static str) -> Work {
        Work { api, ops: Vec::new(), answer: S_OK }
    }

    /// 呼ばれた API の名前。
    ///
    /// # 契約
    /// - 後: [`Work::new`] に渡した名前
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Work) -> &str)]
    pub(super) const fn api(&self) -> &'static str {
        self.api
    }

    /// 次に進める手順を `ops` にする。
    ///
    /// # 契約
    /// - 後: `ops` を前から順に進めてから、今の残りを進める @kani(oleaut_work_order)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Work, &[Op]))]
    pub(super) fn next(&mut self, ops: &[Op]) {
        self.ops.extend(ops.iter().rev());
    }

    /// 失敗 `code` で、残りを後始末だけにする。
    ///
    /// # 契約
    /// - 後: 答えは `code` で、残りは [`Op::on_failure`] の手順が元の順に並ぶ @test(sake::guests saown::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Work, u32))]
    fn fail(&mut self, code: u32) {
        self.answer = code;
        let mut kept = Vec::new();
        for op in &self.ops {
            if let Some(cleanup) = op.on_failure() {
                kept.push(cleanup);
            }
        }
        self.ops = kept;
    }
}

/// 手順 `op` を進める。
///
/// # 契約
/// - 拒む: 失敗の HRESULT か access violation の答え、測っていない使い方と kome の失敗なら `End`
/// - 後: 続く手順を `work` に積む。ゲストの関数を呼ぶなら、そのオブジェクトと関数 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 手順の途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Work, Op) -> Result<Option<(u32, Method)>, Stop>)]
fn step(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Work, op: Op) -> Result<Option<(u32, Method)>, Stop> {
    match op {
        Op::Keep(0) | Op::Release(0) => {}
        Op::Keep(object) => return Ok(Some((object, Method::Keep))),
        Op::Release(object) => return Ok(Some((object, Method::Release))),
        Op::FreeText(string) => bstr::release(ctx, work.api(), string)?,
        Op::Word { at, word } => put(ctx, Va::new(at), &word.to_le_bytes())?,
        Op::Kind { at, kind } => put(ctx, Va::new(at), &kind.to_le_bytes())?,
        Op::Clear { at, quiet } => variant::clear(ctx, work, at, quiet)?,
        Op::Place { to, from } => variant::place(ctx, work, to, from)?,
        Op::Follow { to, from, nested } => variant::follow(ctx, work, to, from, nested)?,
        Op::Elements(elements) => elements::step(ctx, work, elements)?,
        Op::Finish { array, bytes, whole } => release::finish(ctx, work.api(), array, bytes, whole)?,
        Op::Resize(change) => redim::resize(ctx, work.api(), change)?,
        Op::Made { array, out } => put(ctx, Va::new(out), &array.to_le_bytes())?,
        Op::Discard { array, out } => copy::discard(ctx, work, array, out)?,
        Op::Unlock(array) => release::unlock(ctx, array)?,
    }
    Ok(None)
}

/// 処理 `work` の手順の失敗 `stop` を受ける。
///
/// # 契約
/// - 拒む: 実行の終わりなら `End`
/// - 後: 失敗の HRESULT なら残りを後始末だけにして `None`、他の答え (access violation) ならそれ
/// - 変える: work
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Work, Stop) -> Result<Option<Reply>, End>)]
fn stopped(work: &mut Work, stop: Stop) -> Result<Option<Reply>, End> {
    match stop {
        Stop::Answer(Reply::Return(code)) => {
            work.fail(code);
            Ok(None)
        }
        Stop::Answer(reply) => Ok(Some(reply)),
        Stop::End(end) => Err(end),
    }
}

/// 処理 `work` を、始めの手順を積んだ結果 `first` から進める。
///
/// # 契約
/// - 拒む: [`run`] の拒むもの
/// - 後: 始めに失敗していれば後始末だけを進めてその答え、他は [`run`] @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Work, Result<(), Stop>) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Oleaut32>, mut work: Work, first: Result<(), Stop>) -> Result<Reply, End> {
    if let Err(stop) = first && let Some(reply) = stopped(&mut work, stop)? {
        return Ok(reply);
    }
    run(ctx, work)
}

/// 処理 `work` を、ゲストの関数を呼ぶか終わるまで進める。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 全て進めた答え、失敗の HRESULT、access violation の答えか、ゲストの関数の呼び出し @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 手順は VARIANT か配列の要素一つにつき決まった数しか増えないので、必ず終わる。
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Work) -> Result<Reply, End>)]
pub(in crate::win) fn run(ctx: &mut Ctx<'_, '_, Oleaut32>, mut work: Work) -> Result<Reply, End> {
    while let Some(op) = work.ops.pop() {
        match step(ctx, &mut work, op) {
            Ok(None) => {}
            Ok(Some((object, method))) => return call(ctx, object, method, Vec::new(), Then::Automation(Box::new(work))),
            Err(stop) => {
                if let Some(reply) = stopped(&mut work, stop)? {
                    return Ok(reply);
                }
            }
        }
    }
    Ok(Reply::Return(work.answer))
}
