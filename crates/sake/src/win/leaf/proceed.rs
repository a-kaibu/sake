//! 処理の続け方。

use super::*;

/// 手続きを呼んで、その答えで次にすることを決める葉の DLL。[`leaf!`] に `continues` で続きの型を書くと、この trait が付き、[`Continues`] を書かないと
/// コンパイルできない。
pub trait Continuing {
    /// 自分の DLL。
    const DLL: Dll;

    /// 手続きが戻った後の続き。呼び出しの記録 ([`Then`]) に、書いた形で入れて待つ。
    type Next: Save;
}

/// 続きの進め方。
pub trait Continues: DllState + Continuing {
    /// 手続きが `result` で戻った後の続き `next`。`contents` は渡した中身を読み戻したもの。
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Self::Next, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End>;
}

/// 書いた続きと、手続きの結果と読み戻した中身から、続きを進める関数。
type Continue = fn(&mut Loans<'_>, (&mut Windows, &mut Env<'_>), At, &[u8], (u32, &[Vec<u8>])) -> Result<Reply, End>;

/// [`Continue`]。切れ端への参照と同じ構造体 ([`Leaf`]) に直に置くと Flux が止まるので、包む。
#[derive(Clone, Copy, Debug)]
pub struct Proceed(Continue);

impl Proceed {
    /// DLL `D` の続きの進め方。
    #[must_use]
    pub const fn of<D: Continues>() -> Proceed {
        Proceed(proceed::<D>)
    }
}

/// 葉の DLL の続き。どの DLL のものかと、書いた続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Resume {
    dll: Dll,
    next: Vec<u8>,
}

impl Resume {
    /// 手続きが `returned` (結果と、読み戻した中身) で戻った後へ進む。
    pub(in crate::win) fn run(&self, loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        let proceed = win.core.leaves.get(self.dll).and_then(|leaf| leaf.continues).ok_or(state("続きを持たない DLL"))?;
        (proceed.0)(loans, (win, env), at, &self.next, returned)
    }
}

/// DLL `D` の、書いた続き `next` を進める。
fn proceed<D: Continues>(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, next: &[u8], (result, contents): (u32, &[Vec<u8>])) -> Result<Reply, End> {
    let next = sake_save::read(next).map_err(|_| state("読めない続き"))?;
    D::returned(&mut enter::<D>(loans, process, at)?, next, result, contents)
}

/// 手続きが戻ったら、DLL `D` の `next` を続ける ([`Continues::returned`])。
#[must_use]
pub fn then<D: Continues>(next: &D::Next) -> Then {
    Then::Leaf(Resume { dll: D::DLL, next: sake_save::write(next) })
}

/// 手続き `target` を引数 `args` で呼び、戻ったら `next` を続ける ([`Continues::returned`])。
pub fn call<D: Continues>(_: &mut Ctx<'_, '_, D>, target: u32, args: Vec<Arg>, next: &D::Next) -> Reply {
    Reply::Call(Callback { target, args: args.into(), then: then::<D>(next) })
}

/// ゲストのオブジェクト `object` の `slot` 番目の、float を返す方法を `object` だけを引数にして呼び、戻ったら返した単精度のビットを結果にして `next` を続ける。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: ST(0) を取り出して [`Continues::returned`] の結果にする呼び出し @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub fn call_single<D: Continues>(ctx: &mut Ctx<'_, '_, D>, object: ComObject, slot: u32, next: &D::Next) -> Result<Reply, End> {
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Call(Callback { target, args: vec![Arg::Value(object.0)].into(), then: Then::LeafSingle(Resume { dll: D::DLL, next: sake_save::write(next) }) }))
}

/// ゲストのオブジェクト `object` の、仮想関数の表の `slot` 番目の方法を `object` と `rest` を引数にして呼び、戻ったら `next` を続ける。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: `object` を最初の引数にした [`call`] @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub fn call_method<D: Continues>(ctx: &mut Ctx<'_, '_, D>, object: ComObject, slot: u32, rest: Vec<Arg>, next: &D::Next) -> Result<Reply, End> {
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let mut args = vec![Arg::Value(object.0)];
    args.extend(rest);
    Ok(call(ctx, target, args, next))
}
