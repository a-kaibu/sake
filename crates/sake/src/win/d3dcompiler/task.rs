//! ゲストの関数を呼びながら進む d3dcompiler_47 の仕事: ファイルの読み書きは kernel32 の関数で、取り込みは呼び手の手続きで行う。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;

use super::files::{Loading, Saving};
use super::preprocessing::Preprocessing;
use super::{D3dcompiler, needs};

/// 途中の仕事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// D3DReadFileToBlob。
    Load(Loading),
    /// D3DWriteBlobToFile。
    Save(Saving),
    /// D3DPreprocess。
    Preprocess(Preprocessing),
}

/// 途中の仕事を持ってゲストの関数を呼ぶところ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// kernel32 の関数。
    Kernel(&'static str),
    /// 番地の関数。
    At(u32),
}

/// 関数 `target` を引数 `args` で呼び、戻ったら仕事 `task` を続ける。
///
/// # 契約
/// - 拒む: 入口が尽きたら `Unsupported`、kernel32 に無い名前なら `End`
/// - 後: ゲストの呼び出しの答え @test(sake::guests d3dpreinc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
///
/// 篩型で絞らない: 引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Target, Vec<Arg>, Task) -> Result<Reply, End>)]
pub(super) fn call(ctx: &mut Ctx<'_, '_, D3dcompiler>, target: Target, args: Vec<Arg>, task: Task) -> Result<Reply, End> {
    let target = match target {
        Target::Kernel(name) => needs::kernel(ctx, name)?,
        Target::At(at) => at,
    };
    Ok(Reply::Call(Callback { target, args, then: Then::Shader(Box::new(task)) }))
}

/// ゲストのオブジェクト `object` の、表の `slot` 番目の方法の番地。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 表に書いてある番地 @test(sake::guests d3dpreinc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32, u32) -> Result<Result<u32, Reply>, End>)]
pub(super) fn method(ctx: &mut Ctx<'_, '_, D3dcompiler>, object: u32, slot: u32) -> Result<Result<u32, Reply>, End> {
    match ctx.read_or_raise::<u32>(Va::new(object))? {
        Ok(table) => ctx.read_or_raise::<u32>(Va::new(table.wrapping_add(slot.wrapping_mul(4)))),
        Err(reply) => Ok(Err(reply)),
    }
}

/// 待っていた関数が `result` で戻った、仕事 `task` の続き。`contents` は渡した中身を読み戻したもの。
///
/// # 契約
/// - 拒む: 仕事ごとの続きの拒むもの
/// - 後: 仕事ごとの続きの答え @test(sake::guests d3dpreinc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 値はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Task, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, D3dcompiler>, task: Task, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match task {
        Task::Load(loading) => loading.returned(ctx, result, contents),
        Task::Save(saving) => saving.returned(ctx, result),
        Task::Preprocess(preprocessing) => preprocessing.returned(ctx, result, contents),
    }
}
