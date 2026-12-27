//! dnsapi (DNS の名前) の関数の表と、状態を借りるビュー。処理は `sake-dnsapi-core`。

use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_dnsapi_core::Dns;
use sake_dnsapi_core::compare::{SetCompare, record_compare, set_detach};
use sake_dnsapi_core::copy::CopyRecords;
use sake_dnsapi_core::names::{compare_a, compare_w, validate_a, validate_utf8, validate_w};
use sake_dnsapi_core::records::{Extract, Free};
use sake_save::Save;

/// dnsapi の状態 (プロセスごと。`sake_windows::leaves` が持つ)。関数は何も覚えない。
#[derive(Debug, Default, Save)]
pub struct Dnsapi;

sake::win::leaf::leaf!(Dnsapi, Dnsapi);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 14] = [
    only_32_bit(api!(Dnsapi, "DnsExtractRecordsFromMessage_UTF8", step(view) Extract<false>)),
    only_32_bit(api!(Dnsapi, "DnsExtractRecordsFromMessage_W", step(view) Extract<true>)),
    only_32_bit(api!(Dnsapi, "DnsFree", step(view) Free<false>)),
    only_32_bit(api!(Dnsapi, "DnsNameCompare_A", pure(view) compare_a)),
    only_32_bit(api!(Dnsapi, "DnsNameCompare_W", pure(view) compare_w)),
    only_32_bit(api!(Dnsapi, "DnsRecordCompare", pure(view) record_compare)),
    only_32_bit(api!(Dnsapi, "DnsRecordCopyEx", step(view) CopyRecords<false>)),
    only_32_bit(api!(Dnsapi, "DnsRecordListFree", step(view) Free<true>)),
    only_32_bit(api!(Dnsapi, "DnsRecordSetCompare", step(view) SetCompare)),
    only_32_bit(api!(Dnsapi, "DnsRecordSetCopyEx", step(view) CopyRecords<true>)),
    only_32_bit(api!(Dnsapi, "DnsRecordSetDetach", pure(view) set_detach)),
    only_32_bit(api!(Dnsapi, "DnsValidateName_A", pure(view) validate_a)),
    only_32_bit(api!(Dnsapi, "DnsValidateName_UTF8", pure(view) validate_utf8)),
    only_32_bit(api!(Dnsapi, "DnsValidateName_W", pure(view) validate_w)),
];

impl sake::win::ctx::SetsLastError for Dnsapi {}

/// 32 ビットのプログラムの呼び出しだけを扱う行 (DNS_RECORD の番地の欄は 4 バイト)。
const fn only_32_bit(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}

/// 処理の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Dnsapi>) -> Dns<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Dns { guest: Guest::new(env, process), code_page: core.code_page }
}
