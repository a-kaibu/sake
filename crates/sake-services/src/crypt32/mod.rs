//! crypt32 (証明書と暗号の文字列) の関数。

use sake::win::api::api;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_crypt32_core::calls;
use sake_crypt32_core::store::certs::{EnumCertificates, FindCertificate, FreeContext};
use sake_crypt32_core::store::{self, messages, names};
use sake_crypt32_core::query::object::{Inquirer, QueryObject};
use sake_save::Save;
use sake_winfiles::directories::Directories;

/// crypt32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Crypt32 {
    /// 開いた署名のメッセージと証明書の入れ物、渡した CERT_CONTEXT。
    store: store::Store,
}

sake::win::leaf::leaf!(Crypt32, Crypt32);

/// 文字列とバイトの列の変換。処理は sake-crypt32-core。
static STRINGS: [sake::win::api::Api; 4] = [
    api!(Crypt32, "CryptBinaryToStringA", pure(strings) calls::binary_to_string_a),
    api!(Crypt32, "CryptBinaryToStringW", pure(strings) calls::binary_to_string_w),
    api!(Crypt32, "CryptStringToBinaryA", pure(strings) calls::string_to_binary_a),
    api!(Crypt32, "CryptStringToBinaryW", pure(strings) calls::string_to_binary_w),
];

/// 文字列の関数が借りる状態。
fn strings<'a>(ctx: &'a mut Ctx<'_, '_, Crypt32>) -> calls::Strings<'a> {
    let code_page = ctx.core().code_page;
    let process = ctx.process();
    calls::Strings { guest: Guest::new(ctx.env(), process), code_page }
}

/// 開いたメッセージと証明書を読む関数。処理は sake-crypt32-core。
static CERTIFICATES: [sake::win::api::Api; 10] = [
    api!(Crypt32, "CryptQueryObject", step(inquirer) QueryObject),
    api!(Crypt32, "CryptMsgGetParam", pure(certificates) messages::msg_get_param),
    api!(Crypt32, "CryptMsgClose", pure(certificates) messages::msg_close),
    api!(Crypt32, "CertCloseStore", pure(certificates) messages::store_close),
    api!(Crypt32, "CertFindCertificateInStore", step(certificates) FindCertificate),
    api!(Crypt32, "CertEnumCertificatesInStore", step(certificates) EnumCertificates),
    api!(Crypt32, "CertFreeCertificateContext", step(certificates) FreeContext),
    api!(Crypt32, "CertGetNameStringW", pure(certificates) names::name_string),
    api!(Crypt32, "CertGetCertificateContextProperty", pure(certificates) names::context_property),
    api!(Crypt32, "CertNameToStrW", pure(certificates) names::name_to_text),
];

/// 証明書の関数が借りる状態。
fn certificates<'a>(ctx: &'a mut Ctx<'_, '_, Crypt32>) -> store::View<'a> {
    let word = ctx.view().word();
    let process = ctx.process();
    let (crypt32, _, env) = ctx.neighbours();
    store::View { guest: Guest::new(env, process), state: &mut crypt32.store, word }
}

/// CryptQueryObject が借りる口。
fn inquirer<'a>(ctx: &'a mut Ctx<'_, '_, Crypt32>) -> Box<dyn Inquirer + 'a> {
    Box::new(Inquiry(ctx))
}

/// 関数の文脈の、ファイルと開いたものの口。
struct Inquiry<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Crypt32>);

impl Inquirer for Inquiry<'_, '_, '_> {
    fn names(&mut self) -> Box<dyn Directories + '_> {
        Box::new(self.0.base())
    }

    fn store(&mut self) -> &mut store::Store {
        &mut self.0.dll_mut().store
    }
}

/// この DLL の関数の表。
static TABLES: &[&[sake::win::api::Api]] = &[
    &STRINGS,
    &CERTIFICATES,
];

impl sake::win::ctx::SetsLastError for Crypt32 {}
