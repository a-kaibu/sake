//! 数と通貨の書式の関数の表。処理は [`sake_kernel32_core::locale::formats`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::step::Guest;
use sake_kernel32_core::locale::formats::calls::{Formatting, get_currency_format_a, get_currency_format_ex, get_currency_format_w, get_number_format_a, get_number_format_ex, get_number_format_w};

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetNumberFormatA", narrow pure(formatting) get_number_format_a),
    api!(Kernel32, "GetNumberFormatW", narrow pure(formatting) get_number_format_w),
    api!(Kernel32, "GetNumberFormatEx", narrow pure(formatting) get_number_format_ex),
    api!(Kernel32, "GetCurrencyFormatA", narrow pure(formatting) get_currency_format_a),
    api!(Kernel32, "GetCurrencyFormatW", narrow pure(formatting) get_currency_format_w),
    api!(Kernel32, "GetCurrencyFormatEx", narrow pure(formatting) get_currency_format_ex),
];

fn formatting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Formatting<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Formatting { code_page: core.code_page, guest: Guest::new(env, process) }
}
