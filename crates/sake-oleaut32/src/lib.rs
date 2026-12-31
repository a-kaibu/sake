//! oleaut32 の関数と、その状態。

use sake_gdi32::Gdi;
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::api::api;
use sake::guest::Va;
use needs::guest;
use sake::run::CodePage;
use sake_oleaut32_core::compare::Comparing;
use sake_variant::locale::Locale;
use sake::win::args::{Flags, HighHalf, LocaleNumber, LowHalf};
use sake::win::step::{Blocks, concluded};
use sake_oleaut32_core::errand::Calling;
use sake_oleaut32_core::holding::{self, retype};
use sake_oleaut32_core::safearray::{access, calls, copy, destroy, make, redim};
use sake::win::word::Word;
use sake_oleaut32_core::strings;
use sake_oleaut32_core::arithmetic;
use sake_oleaut32_core::variant::Speaking;

#[cfg(flux)]
extern crate flux_core;

mod bstr;
mod errinfo;
mod needs;
mod picture;

/// oleaut32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Oleaut32 {
    pub(crate) pictures: sake_oleaut32_core::picture::Pictures,
}

sake::win::leaf::leaf!(Oleaut32, Oleaut32, over Gdi, interfaces &picture::INTERFACES);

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
    let default = default_locale(ctx);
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

/// VARIANT と SAFEARRAY の、途中でゲストのオブジェクトを呼びうる関数と、次元・範囲・錠の関数。処理は sake-oleaut32-core。
static HOLDING: [sake::win::api::Api; 12] = [
    api!(Oleaut32, "VariantClear", step(calling) holding::VariantClear),
    api!(Oleaut32, "VariantCopy", step(calling) holding::VariantCopy),
    api!(Oleaut32, "VariantCopyInd", narrow step(calling) holding::VariantCopyInd),
    api!(Oleaut32, "VariantInit", narrow pure(calling) holding::variant_init),
    api!(Oleaut32, "VariantChangeType", narrow step(calling) retype::VariantChangeType),
    api!(Oleaut32, "VariantChangeTypeEx", narrow step(calling) retype::VariantChangeTypeEx),
    api!(Oleaut32, "SafeArrayDestroy", narrow step(calling) destroy::SafeArrayDestroy),
    api!(Oleaut32, "SafeArrayDestroyData", narrow step(calling) destroy::SafeArrayDestroyData),
    api!(Oleaut32, "SafeArrayDestroyDescriptor", narrow pure(blocks) destroy::safe_array_destroy_descriptor),
    api!(Oleaut32, "SafeArrayRedim", narrow step(calling) redim::SafeArrayRedim),
    api!(Oleaut32, "SafeArrayCopy", narrow step(calling) copy::SafeArrayCopy),
    api!(Oleaut32, "SafeArrayCopyData", narrow step(calling) copy::SafeArrayCopyData),
];

/// SAFEARRAY の範囲・錠・要素の関数。
static ACCESS: [sake::win::api::Api; 12] = [
    api!(Oleaut32, "SafeArrayAccessData", narrow pure(guest) calls::safe_array_access_data),
    api!(Oleaut32, "SafeArrayGetDim", narrow pure(guest) calls::safe_array_get_dim),
    api!(Oleaut32, "SafeArrayGetElement", narrow step(calling) access::SafeArrayGetElement),
    api!(Oleaut32, "SafeArrayGetElemsize", narrow pure(guest) calls::safe_array_get_elemsize),
    api!(Oleaut32, "SafeArrayGetLBound", narrow pure(guest) calls::safe_array_get_lbound),
    api!(Oleaut32, "SafeArrayGetUBound", narrow pure(guest) calls::safe_array_get_ubound),
    api!(Oleaut32, "SafeArrayGetVartype", narrow pure(guest) calls::safe_array_get_vartype),
    api!(Oleaut32, "SafeArrayLock", narrow pure(guest) calls::safe_array_lock),
    api!(Oleaut32, "SafeArrayPtrOfIndex", narrow pure(guest) calls::safe_array_ptr_of_index),
    api!(Oleaut32, "SafeArrayPutElement", narrow step(calling) access::SafeArrayPutElement),
    api!(Oleaut32, "SafeArrayUnaccessData", narrow pure(guest) calls::safe_array_unlock),
    api!(Oleaut32, "SafeArrayUnlock", narrow pure(guest) calls::safe_array_unlock),
];

/// オブジェクトを呼びうる関数が借りる、メモリとヒープと日付と、ロケールと番地の幅。
fn calling<'a>(ctx: &'a mut Ctx<'_, '_, Oleaut32>) -> Calling<'a> {
    let default = default_locale(ctx);
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    Calling { machine: ctx, default, word }
}

/// 値を比べる関数。処理は sake-oleaut32-core。
static COMPARISONS: [sake::win::api::Api; 2] = [
    api!(Oleaut32, "VarBstrCmp", narrow pure(comparing) sake_oleaut32_core::compare::var_bstr_cmp),
    api!(Oleaut32, "VarCmp", narrow pure(comparing) sake_oleaut32_core::compare::var_cmp),
];

/// 比べる関数が借りる、メモリとヒープと並べ方の覚えと既定のロケール。
fn comparing<'a>(ctx: &'a mut Ctx<'_, '_, Oleaut32>) -> Comparing<'a> {
    let default = default_locale(ctx);
    Comparing { machine: ctx, default }
}

/// プロセスのコードページのロケール。
///
/// # 契約
/// - 後: 日本語のコードページなら日本語、西欧なら英語 @test(sake::guests varcmphard::the_default_host_matches_windows)
const fn default_locale(ctx: &Ctx<'_, '_, Oleaut32>) -> Locale {
    match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    }
}

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &bstr::APIS,
    &errinfo::APIS,
    &picture::APIS,
    &MAKERS,
    &STRINGS,
    &ARITHMETIC,
    &COMPARISONS,
    &HOLDING,
    &ACCESS,
];

impl sake::win::ctx::SetsLastError for Oleaut32 {}
