//! 環境変数 (kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `GetEnvironmentStrings`・`FreeEnvironmentStringsA`・`GetEnvironmentStringsW`・`FreeEnvironmentStringsW`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI コードページから UTF-16 にした写しを
//! 置く (guest/envw.golden)。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::env_copies::env_copies;
use sake::win::step::Guest;
use sake_kernel32_core::environ::calls::copies::{
    free_environment_strings_a, free_environment_strings_w, get_environment_strings_a, get_environment_strings_w,
};
use sake_kernel32_core::environ::calls::{
    Variables, expand_environment_strings_a, expand_environment_strings_w, get_environment_variable_a, get_environment_variable_w, set_environment_variable_a,
    set_environment_variable_w,
};

/// 環境変数の関数。
pub static APIS: [Api; 11] = [
    // 32 ビットだけの行は、x64 のゲストで実機の記録を取っていない。
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetEnvironmentVariableA", pure(variables) get_environment_variable_a) },
    api!(Kernel32, "SetEnvironmentVariableA", pure(variables) set_environment_variable_a),
    api!(Kernel32, "GetEnvironmentVariableW", pure(variables) get_environment_variable_w),
    api!(Kernel32, "SetEnvironmentVariableW", pure(variables) set_environment_variable_w),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "ExpandEnvironmentStringsA", pure(variables) expand_environment_strings_a) },
    api!(Kernel32, "ExpandEnvironmentStringsW", pure(variables) expand_environment_strings_w),
    api!(Kernel32, "GetEnvironmentStringsA", pure(env_copies) get_environment_strings_a),
    // kernel32 は接尾辞の無い名前も ANSI の写しとして出す (guest/environ.golden の plain.*)。
    api!(Kernel32, "GetEnvironmentStrings", narrow pure(env_copies) get_environment_strings_a),
    api!(Kernel32, "FreeEnvironmentStringsA", pure(env_copies) free_environment_strings_a),
    api!(Kernel32, "GetEnvironmentStringsW", pure(env_copies) get_environment_strings_w),
    api!(Kernel32, "FreeEnvironmentStringsW", pure(env_copies) free_environment_strings_w),
];

/// 環境変数を読み書きする関数の借りる状態。
fn variables<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Variables<'a> {
    let (process, code_page) = (ctx.process(), ctx.core().code_page);
    let (kernel32, _, _, env) = ctx.layers();
    Variables { environment: &mut kernel32.environment, code_page, guest: Guest::new(env, process) }
}
