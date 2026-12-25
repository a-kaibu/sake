//! 並べ方の重みで決まる名前の比べ方 (`guest/dnslike.c`) で、sake が答えずに止まることを確かめる。

use sake::end::{End, Unsupported};
use sake::run::Options;
use sake_host_fake::{Behavior, FakeHost};
use sake_services::dnsapi::cases::DnsapiCase;
use sake_testkit::{DNSLIKE, DNSLIKE_GOLDEN};
use sake_windows::Run;

/// Windows が同じと答える `^` と U+02C6 は、大文字の写しでは違うので、最初の比べ方で止まる。
#[test]
fn the_guest_stops_where_windows_weighs_characters() -> Result<(), String> {
    let golden = std::str::from_utf8(DNSLIKE_GOLDEN).map_err(|error| format!("guest/dnslike.golden が UTF-8 でない: {error}"))?;
    let same: Vec<&str> = golden.lines().filter_map(|line| line.strip_prefix("like.")?.strip_suffix("=1")).collect();
    if same != ["caret", "ignored", "sharp", "greek", "kelvin", "same", "case"] {
        return Err(format!("Windows が同じと答えた組が {same:?}"));
    }
    let outcome = FakeHost::new(Behavior::default()).run(DNSLIKE, Options::default());
    let expected = End::Unsupported(Unsupported::Api { api: "DnsNameCompare_W", case: DnsapiCase::NonAsciiName.into() });
    if outcome.end == expected { Ok(()) } else { Err(format!("止まり方が {:?}", outcome.end)) }
}
