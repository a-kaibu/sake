//! プロセス環境 (PEB) と、そこから指す起動の引数 (RTL_USER_PROCESS_PARAMETERS)。どちらもシステムの範囲の一ページに置く。
//!
//! 静的に組み込まれた UCRT は起動の引数の印を読んで、スレッドの始まりと終了の処理がアプリの方針を聞くかを決める
//! (guest/crtthread.golden の params.*)。

use sake_kernel32_core::memory::regions::At;
use kome::ProcessId;

use crate::end::End;
use crate::guest::{PAGE, Va};
use crate::win::abi;
use crate::win::env::Env;
use crate::win::handles::Handle;
use crate::win::state;

/// ページの中で起動の引数を置く場所 (プロセス環境の構造は 32 ビットで 0x480、64 ビットで 0x7D0 バイトで終わる)。
const PARAMETERS_AT: u32 = 0x800;
/// 起動の引数の、領域の大きさ・使っている長さ・印の場所。
const MAXIMUM_LENGTH: u32 = 0x00;
const LENGTH: u32 = 0x04;
const FLAGS: u32 = 0x08;

/// アプリの幅ごとの、欄の場所。
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    /// プロセス環境の、実行ファイルの基底と、起動の引数への指し先。
    image_base: u32,
    parameters: u32,
    /// 起動の引数の構造の大きさ (文字列を含まない)。
    length: u32,
    /// 起動の引数の、標準のハンドル (入力・出力・エラー)。
    standard: [u32; 3],
}

/// 32 ビットのプロセス環境。
pub(super) const NARROW: Shape = Shape { image_base: 0x08, parameters: 0x10, length: 0x2A4, standard: [0x18, 0x1C, 0x20] };
/// 64 ビットのプロセス環境。番地とハンドルの上の 32 ビットは、0 で埋まったページのまま。
pub(super) const WIDE: Shape = Shape { image_base: 0x10, parameters: 0x20, length: 0x440, standard: [0x20, 0x28, 0x30] };

/// 起動の引数の印: 中の指し先がアドレスになっている (RTL_USER_PROC_PARAMS_NORMALIZED)。一番上のビットは保護された
/// プロセスの印で、立たない (guest/crtthread.golden の params.flags_top)。
const NORMALIZED: u32 = 1;

/// 0 で埋まったページ `peb` に、形 `shape` のプロセス環境と起動の引数を書く。
///
/// # 契約
/// - 前: `peb` は書ける 0 で埋まった一ページ @caller
/// - 拒む: ページへ書けなければ `End`
/// - 後: 実行ファイルの基底、起動の引数への指し先、起動の引数の長さ・印・標準のハンドルを書き、他の欄は 0 @test(sake::guests crtthread::the_default_host_matches_windows)
#[flux_rs::spec(fn(ProcessId, &mut Env, Shape, Va, Va, [Handle; 3]) -> Result<(), End>)]
pub(super) fn fill(process: ProcessId, env: &mut Env<'_>, shape: Shape, peb: Va, base: Va, standard: [Handle; 3]) -> Result<(), End> {
    let parameters = peb.wrapping_add(PARAMETERS_AT);
    abi::batch(process, env, |memory| {
        memory.write_u32(Va::new(At { base: peb.get(), offset: shape.image_base }.address()), base.get())?;
        memory.write_u32(Va::new(At { base: peb.get(), offset: shape.parameters }.address()), parameters.get())?;
        memory.write_u32(parameters.wrapping_add(MAXIMUM_LENGTH), PAGE.wrapping_sub(PARAMETERS_AT))?;
        memory.write_u32(parameters.wrapping_add(LENGTH), shape.length)?;
        memory.write_u32(parameters.wrapping_add(FLAGS), NORMALIZED)?;
        shape.standard.into_iter().zip(standard).try_for_each(|(at, handle)| memory.write_u32(Va::new(At { base: parameters.get(), offset: at }.address()), handle.0))
    })?
    .map_err(|_| state("プロセス環境へ書けない"))
}
