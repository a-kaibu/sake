//! ゲストのオブジェクト (IUnknown) の関数の呼び方。

use crate::win::args::ComObject;
use crate::end::End;
use crate::win::Reply;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::{Ctx, DllState};

/// IUnknown の関数。値は表の中の位置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// QueryInterface。
    Query,
    /// AddRef。
    Keep,
    /// Release。
    Release,
    /// IClassFactory の CreateInstance。
    CreateInstance,
}

impl Method {
    /// 関数の表の中の番号。
    ///
    /// # 契約
    /// - 後: 0・1・2・3 @test(sake::guests errinfo::the_default_host_matches_windows)
    #[must_use]
    pub const fn slot(self) -> u32 {
        match self {
            Method::Query => 0,
            Method::Keep => 1,
            Method::Release => 2,
            Method::CreateInstance => 3,
        }
    }
}

/// オブジェクト `object` の関数の番地。
///
/// # 契約
/// - 拒む: [`Ctx::method_at`] の拒むもの
/// - 後: 関数の表の `method` の語 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn<D>(&mut Ctx<D>, u32, Method) -> Result<Result<u32, Reply>, End>)]
pub fn target<D: DllState>(ctx: &mut Ctx<'_, '_, D>, object: u32, method: Method) -> Result<Result<u32, Reply>, End> {
    ctx.method_at(ComObject(object), method.slot())
}

/// オブジェクト `object` の関数を `rest` の引数で呼ぶ。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 呼び、戻ったら `then` へ進む答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn<D>(&mut Ctx<D>, u32, Method, Vec<Arg>, Then) -> Result<Reply, End>)]
pub fn call<D: DllState>(ctx: &mut Ctx<'_, '_, D>, object: u32, method: Method, rest: Vec<Arg>, then: Then) -> Result<Reply, End> {
    let target = match target(ctx, object, method)? {
        Ok(target) => target,
        Err(raised) => return Ok(raised),
    };
    let mut args = vec![Arg::Value(object)];
    args.extend(rest);
    Ok(Reply::Call(Callback { target, args: args.into(), then }))
}
