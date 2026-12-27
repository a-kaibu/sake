//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`・`UnhandledExceptionFilter`) と、ベクタ化されたハンドラの登録
//! (`AddVectoredExceptionHandler`・`AddVectoredContinueHandler` と取り外し。[`crate::win::kernel32::seh::vectored`])。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`crate::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

#[cfg(kani)]
mod proofs;


/// EXCEPTION_EXECUTE_HANDLER。
pub const EXECUTE_HANDLER: u32 = 1;
/// EXCEPTION_CONTINUE_EXECUTION (-1)。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

/// 未処理の例外の関数の答え `value` への UnhandledExceptionFilter の答え。
///
/// # 契約
/// - 後: EXCEPTION_CONTINUE_EXECUTION (-1) はそのまま、他の値は全て EXCEPTION_EXECUTE_HANDLER (0・2・-2 も。guest/uef.golden の search・two・minus_two) @test(sake::guests uef::the_default_host_matches_windows) @kani(unhandled_filter_answer)
///
/// 篩型で絞らない: 答えはどの値でも (比べるだけ)
pub(in crate::win) const fn unhandled(value: u32) -> u32 {
    match value {
        CONTINUE_EXECUTION => CONTINUE_EXECUTION,
        _ => EXECUTE_HANDLER,
    }
}

