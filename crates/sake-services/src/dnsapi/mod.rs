//! dnsapi (DNS の名前) の関数の表と、状態を借りるビュー。処理は `sake-dnsapi-core`。

use sake::win::api::{Api, api};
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
    api!(Dnsapi, "DnsExtractRecordsFromMessage_UTF8", step(view) Extract<false>),
    api!(Dnsapi, "DnsExtractRecordsFromMessage_W", step(view) Extract<true>),
    api!(Dnsapi, "DnsFree", step(view) Free<false>),
    api!(Dnsapi, "DnsNameCompare_A", pure(view) compare_a),
    api!(Dnsapi, "DnsNameCompare_W", pure(view) compare_w),
    api!(Dnsapi, "DnsRecordCompare", pure(view) record_compare),
    api!(Dnsapi, "DnsRecordCopyEx", step(view) CopyRecords<false>),
    api!(Dnsapi, "DnsRecordListFree", step(view) Free<true>),
    api!(Dnsapi, "DnsRecordSetCompare", step(view) SetCompare),
    api!(Dnsapi, "DnsRecordSetCopyEx", step(view) CopyRecords<true>),
    api!(Dnsapi, "DnsRecordSetDetach", pure(view) set_detach),
    api!(Dnsapi, "DnsValidateName_A", pure(view) validate_a),
    api!(Dnsapi, "DnsValidateName_UTF8", pure(view) validate_utf8),
    api!(Dnsapi, "DnsValidateName_W", pure(view) validate_w),
];

impl sake::win::ctx::SetsLastError for Dnsapi {}

/// 処理の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Dnsapi>) -> Dns<'a> {
    let process = ctx.process();
    let (_, core, env) = ctx.parts();
    Dns { guest: Guest::new(env, process), code_page: core.code_page }
}
