//! ゲストのオブジェクト (IUnknown) の関数の呼び方。

use sake_kernel32_core::memory::regions::At;
use sake_kernel32_core::word::Word;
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
    /// 関数の番地が `word` 幅の関数の表の、この関数のバイトの位置。
    ///
    /// # 契約
    /// - 後: 表の 0・1・2・3 番目の語 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
    #[must_use]
    pub const fn offset(self, word: Word) -> u32 {
        match (self, word) {
            (Method::Query, _) => 0,
            (Method::Keep, Word::Narrow) => 4,
            (Method::Keep, Word::Wide) | (Method::Release, Word::Narrow) => 8,
            (Method::CreateInstance, Word::Narrow) => 12,
            (Method::Release, Word::Wide) => 16,
            (Method::CreateInstance, Word::Wide) => 24,
        }
    }
}

/// オブジェクト `object` の関数の番地。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 関数の表の `method` の語 (幅はプログラムの番地の幅) @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn<D>(&mut Ctx<D>, u32, Method) -> Result<Result<u32, Reply>, End>)]
pub fn target<D: DllState>(ctx: &mut Ctx<'_, '_, D>, object: u32, method: Method) -> Result<Result<u32, Reply>, End> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let table = match address_at(ctx, Va::new(object), word)? {
        Ok(table) => table,
        Err(raised) => return Ok(Err(raised)),
    };
    address_at(ctx, Va::new(At { base: table, offset: method.offset(word) }.address()), word)
}

/// `at` に置かれた `word` 幅の番地。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、4 GB 以上の番地と kome の失敗なら `End`
/// - 後: その番地 @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests x64dragdrop::the_default_host_matches_windows)
fn address_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, at: Va, word: Word) -> Result<Result<u32, Reply>, End> {
    match word {
        Word::Narrow => ctx.read_or_raise::<u32>(at),
        Word::Wide => match ctx.read_or_raise::<u64>(at)? {
            Ok(wide) => u32::try_from(wide).map(Ok).map_err(|_| crate::win::state("4 GB 以上の番地のオブジェクト")),
            Err(raised) => Ok(Err(raised)),
        },
    }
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
    Ok(Reply::Call(Callback { target, args, then }))
}
