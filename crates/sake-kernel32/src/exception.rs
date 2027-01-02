//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`・`UnhandledExceptionFilter`) と、ベクタ化されたハンドラの登録
//! (`AddVectoredExceptionHandler`・`AddVectoredContinueHandler` と取り外し。[`sake_kernel32_core::exception::vectored`])。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`sake::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::handlers::handlers;
use sake_kernel32_core::exception::calls::{UnhandledExceptionFilter, add_vectored_continue_handler, add_vectored_exception_handler, remove_vectored_continue_handler, remove_vectored_exception_handler, set_unhandled_exception_filter};

/// 未処理の例外の関数とベクタ化されたハンドラ。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "SetUnhandledExceptionFilter", pure(handlers) set_unhandled_exception_filter),
    api!(Kernel32, "UnhandledExceptionFilter", narrow step(handlers) UnhandledExceptionFilter),
    api!(Kernel32, "AddVectoredExceptionHandler", pure(handlers) add_vectored_exception_handler),
    api!(Kernel32, "RemoveVectoredExceptionHandler", pure(handlers) remove_vectored_exception_handler),
    api!(Kernel32, "AddVectoredContinueHandler", narrow pure(handlers) add_vectored_continue_handler),
    api!(Kernel32, "RemoveVectoredContinueHandler", narrow pure(handlers) remove_vectored_continue_handler),
];
