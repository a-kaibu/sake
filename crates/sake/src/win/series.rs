//! 決まった呼び出しの列: 呼び返しに一つずつ渡す列挙 ([`Calls`]) と、ゲストのオブジェクトの方法を順に呼ぶ仕事 ([`Methods`])。
//!
//! 列は始める前に全て決める。呼び出しの答えで次に呼ぶものが変わる仕事は、DLL ごとの続きにする。

use crate::win::args::ComObject;
use sake_save::Save;
use super::Reply;
use super::callback::{Arg, Callback, Then};
use super::ctx::{Ctx, DllState};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::FALSE;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;

/// 呼び返しが 0 を返したとき。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum OnZero {
    /// 残りを呼ばずに終える。
    #[save(1)]
    Stop,
    /// 答えに関わらず残りを呼ぶ。
    #[save(2)]
    Continue,
    /// 資源の列挙: 残りを呼ばずに、関数の結果を FALSE、最後のエラーを ERROR_RESOURCE_ENUM_USER_STOP にする。
    /// 呼び尽くせば、`clears` なら最後のエラーを 0 にする (guest/enumres.golden)。
    #[save(3)]
    ResourceEnum {
        /// 呼び尽くしたときに最後のエラーを 0 にするか。
        #[save(1)]
        clears: bool,
    },
}

/// 同じ手続きへの呼び出しの列。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Calls {
    /// 呼ぶ手続き。
    #[save(1)]
    target: Va,
    /// 残りの呼び出しの引数 (後ろから呼ぶ)。
    #[save(2)]
    rest: Vec<Vec<Arg>>,
    /// 0 が返ったとき。
    #[save(3)]
    on_zero: OnZero,
    /// 終えたときの関数の結果。
    #[save(4)]
    value: u32,
}

/// 手続き `target` を引数の並び `calls` の順に呼び、終えたら `value` を関数の結果にする。
///
/// # 契約
/// - 後: 並びが空なら `value`。他は初めの引数の呼び出しで、`on_zero` が止めるなら 0 が返った所で、他は尽きた所で `value` @test(sake::guests calinfo::the_default_host_matches_windows) @test(sake::guests d3d9rule::the_default_host_matches_windows)
#[must_use]
pub fn each(target: Va, mut calls: Vec<Vec<Arg>>, on_zero: OnZero, value: u32) -> Reply {
    calls.reverse();
    Box::new(Calls { target, rest: calls, on_zero, value }).next()
}

impl Calls {
    /// 呼び返しの中の例外を、呼んだ関数が受け止めるか。
    pub(super) const fn guarded(&self) -> bool {
        match self.on_zero {
            OnZero::ResourceEnum { clears: _ } => true,
            OnZero::Stop | OnZero::Continue => false,
        }
    }

    /// 次の呼び出し。無ければ関数の結果。
    fn next(mut self: Box<Self>) -> Reply {
        match self.rest.pop() {
            Some(args) => Reply::Call(Callback { target: self.target.get(), args, then: Then::Calls(self) }),
            None => Reply::Return(self.value),
        }
    }

    /// 呼び返しが `result` で戻った後。
    pub(in crate::win) fn returned(self: Box<Self>, ctx: &mut Ctx<'_, '_, Kernel32>, result: u32) -> Result<Reply, End> {
        match self.on_zero {
            OnZero::Stop if result == 0 => Ok(Reply::Return(self.value)),
            OnZero::ResourceEnum { clears: _ } if result == 0 => ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, FALSE),
            OnZero::ResourceEnum { clears } => {
                if clears && self.rest.is_empty() {
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                Ok(self.next())
            }
            OnZero::Stop | OnZero::Continue => Ok(self.next()),
        }
    }
}

/// 文字列 (終わりの 0 を含むバイト) だけを渡す呼び出しの引数。
pub(in crate::win) fn texts_only(texts: Vec<Vec<u8>>) -> Vec<Vec<Arg>> {
    texts.into_iter().map(|text| vec![Arg::Block(text)]).collect()
}

/// ゲストのオブジェクトの方法の呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Method {
    /// オブジェクト。
    #[save(1)]
    object: u32,
    /// 仮想関数の表の番号。
    #[save(2)]
    slot: u32,
    /// オブジェクトの後の引数。
    #[save(3)]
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
    #[save(1)]
    rest: Vec<Method>,
    /// 終えたときの関数の結果。
    #[save(2)]
    value: u32,
}

/// 方法 `methods` を並びの順に呼び、答えを見ずに、終えたら `value` を関数の結果にする。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: 仮想関数の表は呼ぶ直前に読み、読めなければ access violation @test(sake::guests dwlayheld::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows) @test(sake::guests dwoutline::the_default_host_matches_windows)
/// - 変える: ctx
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
