//! ゲストの関数を呼びながら進む d3dcompiler_47 の仕事: ファイルの読み書きは kernel32 の関数で、取り込みは呼び手の手続きで行う。

use sake_save::Save;
use sake::win::leaf;
use sake::end::End;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;

use super::compiling::FromFile;
use super::files::{Loading, Saving};
use super::preprocessing::Preprocessing;
use super::{D3dcompiler, needs};

/// 途中の仕事。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Task {
    /// D3DReadFileToBlob。
    #[save(1)]
    Load(#[save(1)] Loading),
    /// D3DWriteBlobToFile。
    #[save(2)]
    Save(#[save(1)] Saving),
    /// ソースを読む関数。
    #[save(3)]
    Preprocess(#[save(1)] Box<Preprocessing>),
    /// D3DCompileFromFile の、ソースを読み終えるまで。
    #[save(4)]
    Compile(#[save(1)] Box<FromFile>),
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
    Ok(leaf::call(ctx, target, args, &task))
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
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, D3dcompiler>, task: Task, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match task {
        Task::Load(loading) => loading.returned(ctx, result, contents),
        Task::Save(saving) => saving.returned(ctx, result),
        Task::Preprocess(preprocessing) => preprocessing.returned(ctx, result, contents),
        Task::Compile(filing) => filing.returned(ctx, result, contents),
    }
}
