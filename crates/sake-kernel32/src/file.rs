//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile の規則は [`sake_winfiles::truncating`]。

use sake::end::End;
use sake::win::Answered;
use sake::win::api::{Api, api};
use sake::win::ctx::{Ctx, DllState};
use sake::win::kernel32::file::whole_bytes;
use sake::win::kernel32::seeking::truncating;
use sake::win::kernel32::standard_handles::standard_handles;
use sake::win::leaf::Finished;
use sake_kernel32_core::handles::standard::{get_std_handle, set_std_handle};
use sake_winfiles::readwrite::{ReadFile, WriteFile};
use sake_winfiles::truncating::SetEndOfFile;

use crate::moving::Mover;

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetStdHandle", pure(standard_handles) get_std_handle),
    api!(Kernel32, "SetStdHandle", pure(standard_handles) set_std_handle),
    api!(Kernel32, "ReadFile", step(truncating, via Mover) ReadFile),
    api!(Kernel32, "WriteFile", step(truncating, via Mover) WriteFile),
    api!(Kernel32, "SetEndOfFile", step(truncating) SetEndOfFile),
];

/// 葉の DLL が [`read_whole`] で出した読み込みの終端に答える: 読んだバイトで `answer` を呼び、答えてからファイルを閉じる。
/// 失敗か取消の終端と、読む途中で変わったファイルは `changed`。
///
/// # 契約
/// - 拒む: ファイルの表に無いファイル (`unlisted`) と `whole_bytes` の拒む終端は `End`、他は `answer` の拒むもの
/// - 後: `answer` の答え @test(sake::guests sigquery::the_default_host_matches_windows) @test(sake::guests verother::the_default_host_matches_windows)
/// - 順序: 答えてからファイルを閉じる
pub fn answer_whole<D: DllState>(
    ctx: &mut Ctx<'_, '_, D>,
    Finished { file, outcome, data, .. }: Finished<'_>,
    (unlisted, changed): (End, End),
    answer: impl FnOnce(&mut Ctx<'_, '_, D>, &[u8]) -> Result<Answered, End>,
) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(unlisted)?;
    let Some(bytes) = whole_bytes(outcome, expected, data)? else { return Err(changed) };
    let answered = answer(ctx, bytes)?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(answered)
}
