//! crypt32 (証明書と暗号の文字列) の関数。

use sake::win::api::api;
use sake::win::ctx::{Ctx, DllState as _};
use sake::win::step::Guest;
use sake_crypt32_core::calls;
use sake_crypt32_core::store::certs::{EnumCertificates, FindCertificate, FreeContext};
use sake_crypt32_core::store::{self, messages, names};
use sake::win::leaf::enter;
use sake_save::Save;

mod needs;
mod query;

/// crypt32 の状態 (プロセスごと。`sake_windows::leaves` が持つ)。
#[derive(Debug, Default, Save)]
pub struct Crypt32 {
    /// 開いた署名のメッセージと証明書の入れ物、渡した CERT_CONTEXT。
    store: store::Store,
    /// ファイルを読むのを待つ CryptQueryObject。
    reads: sake_ordered::BTreeMap<kome::IoId, query::Waiting>,
}

sake::win::leaf::leaf!(Crypt32, Crypt32, reads READS);

/// ファイルの読み込みの続き。
const READS: sake::win::leaf::Reads = sake::win::leaf::Reads {
    settled: |loans, process, at, finished| query::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        let (crypt32, _, _) = Crypt32::lend(loans, win.process()).ok_or(sake::win::state("crypt32 の状態"))?;
        crypt32.reads.remove(&io);
        Ok(())
    },
};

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
static CERTIFICATES: [sake::win::api::Api; 9] = [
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
    let word = query::width(ctx);
    let process = ctx.process();
    let (crypt32, _, env) = ctx.neighbours();
    store::View { guest: Guest::new(env, process), state: &mut crypt32.store, word }
}

/// この DLL の関数の表。src/crypt32/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &STRINGS,
    &CERTIFICATES,
    &query::APIS,
];

impl sake::win::ctx::SetsLastError for Crypt32 {}
