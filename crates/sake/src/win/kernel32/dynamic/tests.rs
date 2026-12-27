//! 動的な読み込みの試験。

use super::routes::apiset_host;

/// 回送先が一度読み込むと放さない DLL (user32) なら、名前を引き当てた後は放さないものになる。放せる回送先 (xaudio2_9) と、回送でない DLL は何も残さない。
#[test]
fn forwarded_kept_dlls_stay() {
    for (stem, stays) in [("usp10", true), ("xaudio2_8", false), ("winmm", false)] {
        let mut modules = super::TableModules::new();
        super::forwarding::keep(&mut modules, stem);
        let kept = |name: &str| modules.get(name).is_some_and(|module| module.imported);
        assert_eq!((kept("user32"), kept("gdi32"), modules.is_empty()), (stays, stays, !stays), "{stem}");
    }
}

/// 回送の DLL は、どれも表の DLL で、回送先の一緒に読み込まれる DLL を測ってある。
#[test]
fn every_forwarding_names_a_measured_dll() {
    for known in super::forwarding::FORWARDING {
        assert!(crate::win::api::Dll::named(known.name).is_some(), "{}", known.name);
        assert!(crate::win::companions::closure(known.brings).is_some(), "{}", known.brings);
    }
}

#[test]
fn only_measured_apiset_names_have_hosts() {
    assert_eq!(apiset_host("API-MS-Win-Core-Synch-l1-2-0.dll"), Some("kernelbase"));
    assert_eq!(apiset_host("api-ms-win-core-processthreads-l1-1-2"), Some("kernel32"));
    assert_eq!(apiset_host("api-ms-win-core-unmeasured-l1-1-0.dll"), None);
    assert_eq!(apiset_host("kernel32.dll"), None);
}
