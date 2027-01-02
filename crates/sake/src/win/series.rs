//! 決まった呼び出しの列: ゲストのオブジェクトの方法を順に呼ぶ仕事 ([`Methods`])。
//!
//! 列は始める前に全て決める。呼び出しの答えで次に呼ぶものが変わる仕事は、DLL ごとの続きにする。

use crate::win::args::ComObject;
use sake_save::Save;
use super::Reply;
use super::callback::{Arg, Callback, Then};
use super::ctx::{Ctx, DllState};
use crate::end::End;

/// ゲストのオブジェクトの方法の呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Method {
    /// オブジェクト。
    object: u32,
    /// 仮想関数の表の番号。
    slot: u32,
    /// オブジェクトの後の引数。
    args: Vec<Arg>,
}

impl Method {
    /// オブジェクト `object` の `slot` 番目の方法を引数 `args` で呼ぶ。
    #[must_use]
    pub const fn new(ComObject(object): ComObject, slot: u32, args: Vec<Arg>) -> Method {
        Method { object, slot, args }
    }

    /// `object` の IUnknown::AddRef。
    #[must_use]
    pub const fn add_ref(object: u32) -> Method {
        Method::new(ComObject(object), 1, Vec::new())
    }

    /// `object` の IUnknown::Release。
    #[must_use]
    pub const fn release(object: u32) -> Method {
        Method::new(ComObject(object), 2, Vec::new())
    }
}

/// ゲストのオブジェクトの方法の呼び出しの列。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Methods {
    /// 残り (後ろから呼ぶ)。
    rest: Vec<Method>,
    /// 終えたときの関数の結果。
    value: u32,
}

/// 方法 `methods` を並びの順に呼び、答えを見ずに、終えたら `value` を関数の結果にする。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: 仮想関数の表は呼ぶ直前に読み、読めなければ access violation @test(sake::guests dwlayheld::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D>, Vec<Method>, u32) -> Result<Reply, End>)]
pub fn methods<D: DllState>(ctx: &mut Ctx<'_, '_, D>, mut methods: Vec<Method>, value: u32) -> Result<Reply, End> {
    methods.reverse();
    Box::new(Methods { rest: methods, value }).next(ctx)
}

impl Methods {
    /// 次の方法を呼ぶ。無ければ関数の結果。
    #[flux_rs::spec(fn(Box<Self>, &mut Ctx<D>) -> Result<Reply, End>)]
    pub(in crate::win) fn next<D: DllState>(mut self: Box<Self>, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        let Some(Method { object, slot, args }) = self.rest.pop() else { return Ok(Reply::Return(self.value)) };
        Ok(match ctx.method_at(ComObject(object), slot)? {
            Ok(target) => {
                let args = core::iter::once(Arg::Value(object)).chain(args).collect();
                Reply::Call(Callback { target, args, then: Then::Methods(self) })
            }
            Err(reply) => reply,
        })
    }
}
