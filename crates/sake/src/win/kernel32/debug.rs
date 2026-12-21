//! デバッガへの文字列 (kernel32 の `OutputDebugStringW`)。
//!
//! Windows は終わりの 0 まで読んだ文字列を、デバッガが受け取る例外として起こす。デバッガが無ければ、その例外を自分の枠の中で
//! 捕まえて戻る (guest/dbgstrw.golden)。sake のプロセスにはデバッガが付かない (`IsDebuggerPresent` は 0) ので、
//! ゲストに見えるのは文字列を読むときのアクセス違反だけになる。

use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::encoding::Encoding;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::lstr::length_of;
use crate::win::{Reply, abi, access_violation};

/// デバッガへの文字列の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "OutputDebugStringW", output_debug_string_w),
];

/// # 契約
/// - 拒む: メモリの経路の障害なら `End`
/// - 後: NULL でない文字列を終わりの 0 まで読んで戻る (最後のエラーは変えない)。読めないアドレスに着いたら、呼んだ位置の access violation の答え @test(sake::guests dbgstrw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn output_debug_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (text,): (u32,)) -> Result<Reply, End> {
    if text == 0 {
        return Ok(Reply::Return(0));
    }
    let eip = ctx.at().eip;
    match abi::batch(ctx.process(), ctx.env(), |mem| length_of(mem, Encoding::Wide, text))? {
        Ok(_) => Ok(Reply::Return(0)),
        Err(fault) => Ok(Reply::Raise(access_violation(eip, fault))),
    }
}
