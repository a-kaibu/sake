//! プロセス環境 (PEB) と、そこから指す起動の引数 (RTL_USER_PROCESS_PARAMETERS)。どちらもシステムの範囲の一ページに置く。
//!
//! 静的に組み込まれた UCRT は起動の引数の印を読んで、スレッドの始まりと終了の処理がアプリの方針を聞くかを決める
//! (guest/crtthread.golden の params.*)。

use kome::ProcessId;

use crate::end::End;
use crate::guest::{PAGE, Va};
use crate::win::abi;
use crate::win::env::Env;
use crate::win::handles::Handle;
use crate::win::state;

/// プロセス環境の中の、実行ファイルの基底と、起動の引数への指し先の場所。
const IMAGE_BASE: u32 = 0x08;
const PROCESS_PARAMETERS: u32 = 0x10;
/// ページの中で起動の引数を置く場所 (プロセス環境の構造は 0x480 バイトで終わる)。
const PARAMETERS_AT: u32 = 0x800;
/// 起動の引数の構造の大きさ (文字列を含まない)。
const PARAMETERS_LEN: u32 = 0x2A4;
/// 起動の引数の、領域の大きさ・使っている長さ・印の場所。標準のハンドル (入力・出力・エラー) は 0x18 から並ぶ。
const MAXIMUM_LENGTH: u32 = 0x00;
const LENGTH: u32 = 0x04;
const FLAGS: u32 = 0x08;
const STANDARD_INPUT: u32 = 0x18;
const STANDARD_OUTPUT: u32 = 0x1C;
const STANDARD_ERROR: u32 = 0x20;
/// 起動の引数の印: 中の指し先がアドレスになっている (RTL_USER_PROC_PARAMS_NORMALIZED)。一番上のビットは保護された
/// プロセスの印で、立たない (guest/crtthread.golden の params.flags_top)。
const NORMALIZED: u32 = 1;

/// 0 で埋まったページ `peb` に、プロセス環境と起動の引数を書く。
///
/// # 契約
/// - 前: `peb` は書ける 0 で埋まった一ページ @caller
/// - 拒む: ページへ書けなければ `End`
/// - 後: 実行ファイルの基底、起動の引数への指し先、起動の引数の長さ・印・標準のハンドルを書き、他の欄は 0 @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はシステムの範囲のどこでも (空きの最も低い所)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, Va, [Handle; 3]) -> Result<(), End>)]
pub(super) fn fill(process: ProcessId, env: &mut Env<'_>, peb: Va, base: Va, standard: [Handle; 3]) -> Result<(), End> {
    let [input, output, error] = standard;
    let parameters = peb.wrapping_add(PARAMETERS_AT);
    abi::batch(process, env, |memory| {
        memory.write_u32(peb.wrapping_add(IMAGE_BASE), base.get())?;
        memory.write_u32(peb.wrapping_add(PROCESS_PARAMETERS), parameters.get())?;
        memory.write_u32(parameters.wrapping_add(MAXIMUM_LENGTH), PAGE.wrapping_sub(PARAMETERS_AT))?;
        memory.write_u32(parameters.wrapping_add(LENGTH), PARAMETERS_LEN)?;
        memory.write_u32(parameters.wrapping_add(FLAGS), NORMALIZED)?;
        memory.write_u32(parameters.wrapping_add(STANDARD_INPUT), input.0)?;
        memory.write_u32(parameters.wrapping_add(STANDARD_OUTPUT), output.0)?;
        memory.write_u32(parameters.wrapping_add(STANDARD_ERROR), error.0)
    })?
    .map_err(|_| state("プロセス環境へ書けない"))
}
