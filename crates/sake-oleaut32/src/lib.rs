//! oleaut32 の関数と、その状態。

use sake_gdi32::Gdi;
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::leaf::Continues;
use sake::win::api::api;
use sake::guest::Va;
use sake::win::args::{Flags, HighHalf, LocaleNumber, LowHalf};
use sake::win::step::{Blocks, concluded};
use sake_oleaut32_core::safearray::make;
use sake_oleaut32_core::strings;
use sake_oleaut32_core::arithmetic;
use sake_oleaut32_core::variant::Speaking;

#[cfg(flux)]
extern crate flux_core;

mod answer;
mod bstr;
mod errinfo;
mod needs;
mod picture;
mod safearray;
mod variant;
mod work;

/// oleaut32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Oleaut32 {
    pub(crate) pictures: picture::Pictures,
}

impl Continues for Oleaut32 {
    #[flux_rs::spec(fn(&mut Ctx<Oleaut32>, work::Errand, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: work::Errand, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        work::returned(ctx, next, result, contents)
    }
}

sake::win::leaf::leaf!(Oleaut32, Oleaut32, continues work::Errand, over Gdi, interfaces &picture::INTERFACES);

/// SAFEARRAY を作る関数。処理は sake-oleaut32-core。
static MAKERS: [sake::win::api::Api; 6] = [
    api!(Oleaut32, "SafeArrayAllocData", narrow pure(blocks) make::safe_array_alloc_data),
    api!(Oleaut32, "SafeArrayAllocDescriptor", narrow pure(blocks) make::safe_array_alloc_descriptor),
    api!(Oleaut32, "SafeArrayAllocDescriptorEx", narrow pure(blocks) make::safe_array_alloc_descriptor_ex),
    api!(Oleaut32, "SafeArrayCreate", narrow pure(blocks) make::safe_array_create),
    api!(Oleaut32, "SafeArrayCreateEx", narrow pure(blocks) make::safe_array_create_ex),
    api!(Oleaut32, "SafeArrayCreateVector", narrow pure(blocks) make::safe_array_create_vector),
];

/// 作る関数が借りる、メモリとヒープ。
fn blocks<'a>(ctx: &'a mut Ctx<'_, '_, Oleaut32>) -> &'a mut dyn Blocks {
    ctx
}

/// 値と文字列の間の関数。処理は sake-oleaut32-core。
static STRINGS: [sake::win::api::Api; 4] = [
    api!(Oleaut32, "VarBstrCat", narrow pure(speaking) strings::var_bstr_cat),
    api!(Oleaut32, "VarBstrFromBool", narrow pure(speaking) strings::var_bstr_from_bool),
    api!(Oleaut32, "VarBstrFromR8", var_bstr_from_r8),
    api!(Oleaut32, "VarParseNumFromStr", narrow pure(speaking) strings::var_parse_num_from_str),
];

/// 文字列を扱う関数が借りる、メモリとヒープと既定のロケール。
fn speaking<'a>(ctx: &'a mut Ctx<'_, '_, Oleaut32>) -> Speaking<'a> {
    let default = variant::change::default_locale(ctx);
    Speaking { machine: ctx, default }
}

/// `VarBstrFromR8(値の二語, ロケール, 旗, 答え)`。処理は [`strings::var_bstr_from_r8`]。倍精度の値を二語で受ける形は x64 に無いので、表の行は 32 ビットだけ。
///
/// # 契約
/// - 拒む: 測っていないロケールと旗は `Unsupported`、kome の失敗なら `End`
/// - 後: core の答え @test(sake::guests varbstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (LowHalf, HighHalf, LocaleNumber, Flags, Va)) -> Result<Reply, End>)]
fn var_bstr_from_r8(ctx: &mut Ctx<'_, '_, Oleaut32>, args: (LowHalf, HighHalf, LocaleNumber, Flags, Va)) -> Result<Reply, End> {
    let done = strings::var_bstr_from_r8(speaking(ctx), args);
    concluded(ctx, "VarBstrFromR8", done)
}

/// VARIANT の計算の関数。処理は sake-oleaut32-core。
static ARITHMETIC: [sake::win::api::Api; 7] = [
    api!(Oleaut32, "VarAdd", narrow pure(speaking) arithmetic::var_add),
    api!(Oleaut32, "VarDiv", narrow pure(speaking) arithmetic::var_div),
    api!(Oleaut32, "VarIdiv", narrow pure(speaking) arithmetic::var_idiv),
    api!(Oleaut32, "VarMod", narrow pure(speaking) arithmetic::var_mod),
    api!(Oleaut32, "VarMul", narrow pure(speaking) arithmetic::var_mul),
    api!(Oleaut32, "VarNeg", narrow pure(speaking) arithmetic::var_neg),
    api!(Oleaut32, "VarSub", narrow pure(speaking) arithmetic::var_sub),
];

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &bstr::APIS,
    &errinfo::APIS,
    &picture::APIS,
    &safearray::access::APIS,
    &safearray::copy::APIS,
    &MAKERS,
    &STRINGS,
    &ARITHMETIC,
    &safearray::redim::APIS,
    &safearray::release::APIS,
    &variant::APIS,
    &variant::change::APIS,
    &variant::change::compare::APIS,
];

impl sake::win::ctx::SetsLastError for Oleaut32 {}
