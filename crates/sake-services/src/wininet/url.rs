//! URL の関数 (InternetCrackUrl・InternetCanonicalizeUrl) の表。処理は [`sake_wininet_core::crack::api`] と [`sake_wininet_core::canon::api`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_winapi::alloc::Blocks;
use sake_wininet_core::canon::api::{internet_canonicalize_url_a, internet_canonicalize_url_w};
use sake_wininet_core::crack::api::{Cracking, Scratch, internet_crack_url_a, internet_crack_url_w};

use crate::wininet::Wininet;

/// URL の関数。
pub static APIS: [Api; 4] = [
    api!(Wininet, "InternetCrackUrlA", pure(mut lent) internet_crack_url_a),
    api!(Wininet, "InternetCrackUrlW", pure(mut lent) internet_crack_url_w),
    api!(Wininet, "InternetCanonicalizeUrlA", pure(memory) internet_canonicalize_url_a),
    api!(Wininet, "InternetCanonicalizeUrlW", pure(memory) internet_canonicalize_url_w),
];

/// 処理の関数へ貸す文脈。
struct Lent<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Wininet>);

/// 処理の関数へ文脈を貸す。
const fn lent<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Wininet>) -> Lent<'a, 'w, 'e> {
    Lent(ctx)
}

impl Cracking for Lent<'_, '_, '_> {
    fn heap(&mut self) -> &mut dyn Blocks {
        self.0
    }

    fn scratch(&mut self) -> &mut Option<Scratch> {
        &mut self.0.dll_mut().scratch
    }
}

/// 呼んだプロセスのメモリ。
fn memory<'a>(ctx: &'a mut Ctx<'_, '_, Wininet>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}
