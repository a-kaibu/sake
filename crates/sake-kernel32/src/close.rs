//! kernel32 の CloseHandle の表の行。規則は [`sake_winfiles::releasing`]。

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::releasing::{close as released, releasing as view};
use sake::win::step::ended;
use sake::win::{Reply, step};
use sake_winfiles::releasing;

/// CloseHandle。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "CloseHandle", pure(view) releasing::close_handle),
];

/// 他の関数の中で、開いているハンドル `handle` を閉じる ([`released`])。
///
/// # Errors
///
/// [`released`] の止まる訳を、`CloseHandle` の止まり方にする。
pub fn close(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, object: Object) -> Result<(), End> {
    released(view(ctx), handle, object).map_err(|halt| ended("CloseHandle", halt))
}

/// 他の関数の中で呼ぶ CloseHandle ([`releasing::close_handle`])。
///
/// # Errors
///
/// [`releasing::close_handle`] の止まる訳。
pub fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Handle,)) -> Result<Reply, End> {
    let answer = releasing::close_handle(view(ctx), args);
    step::concluded(ctx, "CloseHandle", answer)
}
