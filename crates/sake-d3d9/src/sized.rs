//! Direct3D 8 と 9 に共通の、大きさを先に答える方法 (GetPrivateData) のゲストのメモリの読み書き。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::cases::Case;
use sake::win::ctx::{Ctx, DllState};
use sake_d3d9_core::common::early_answer;

/// 私有のデータの要る大きさ `len` を `size` へ書き、データを書く前に答えが決まればその答え。
///
/// # 契約
/// - 拒む: 渡された大きさを読めないか、要る大きさを書けなければ、`cases` の読めない場合か書けない場合の `End`
/// - 後: `size` の語は `len`。答えは [`early_answer`] @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と大きさはどの値でも (ゲストのメモリを読み書きして比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, &str, (C, C), (Va, Va), u32) -> Result<Option<Reply>, End>)]
pub fn sized_answer<D: DllState, C: Into<Case>>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, (unreadable, unwritable): (C, C), (data, size): (Va, Va), len: u32) -> Result<Option<Reply>, End> {
    let room = abi::read_value::<u32>(ctx.process(), ctx.env(), size).or_unsupported(api, unreadable)?;
    abi::write_bytes(ctx.process(), ctx.env(), size, &len.to_le_bytes()).or_unsupported(api, unwritable)?;
    Ok(early_answer(data.get(), room, len).map(Reply::Return))
}
