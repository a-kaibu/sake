//! ゲストのオブジェクト (IUnknown) の関数の呼び方。

use crate::end::End;
use crate::guest::Va;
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
    /// 関数の表の中のバイトの位置。
    ///
    /// # 契約
    /// - 後: 0・4・8・12 @test(sake::guests errinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub const fn offset(self) -> u32 {
        match self {
            Method::Query => 0,
            Method::Keep => 4,
            Method::Release => 8,
            Method::CreateInstance => 12,
        }
    }
}

/// オブジェクト `object` の関数の番地。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 関数の表の `method` の語 @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn<D>(&mut Ctx<D>, u32, Method) -> Result<Result<u32, Reply>, End>)]
pub fn target<D: DllState>(ctx: &mut Ctx<'_, '_, D>, object: u32, method: Method) -> Result<Result<u32, Reply>, End> {
    match ctx.read_or_raise::<u32>(Va::new(object))? {
        Ok(table) => ctx.read_or_raise::<u32>(Va::new(table.wrapping_add(method.offset()))),
        Err(raised) => Ok(Err(raised)),
    }
}

/// オブジェクト `object` の関数を `rest` の引数で呼ぶ。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 呼び、戻ったら `then` へ進む答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの関数を呼ぶだけ)
#[flux_rs::spec(fn<D>(&mut Ctx<D>, u32, Method, Vec<Arg>, Then) -> Result<Reply, End>)]
pub fn call<D: DllState>(ctx: &mut Ctx<'_, '_, D>, object: u32, method: Method, rest: Vec<Arg>, then: Then) -> Result<Reply, End> {
    let target = match target(ctx, object, method)? {
        Ok(target) => target,
        Err(raised) => return Ok(raised),
    };
    let mut args = vec![Arg::Value(object)];
    args.extend(rest);
    Ok(Reply::Call(Callback { target, args, then }))
}
