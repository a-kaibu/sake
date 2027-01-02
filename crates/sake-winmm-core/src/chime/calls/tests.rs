//! 処理の順と、読めない音の扱い。

use proptest::prelude::*;
use sake_winapi::args::{Flags as Bits, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::{PlayArgs, PlaySound, Told, Waiting, Wanting, extended};
use sake_host::HostPath;
use sake_winfiles::whole::Unread;

/// 名前 `found` の指定 `flags` の呼び出しを、何も鳴らず、どの登録も `scheme` で、どのファイルも読めないとして最後まで進める。
fn run(flags: u32, name: &str, scheme: Option<&str>, busy: bool) -> Option<(Answer, u32)> {
    let mut step = PlaySound::<false, PlayArgs>::start((), (Va::new(4), Hinstance(0), Bits(flags))).ok()?;
    let mut reads = 0;
    loop {
        let (ask, next): (Wanting, Waiting) = match step {
            Step::Done(answer) => return Some((answer, reads)),
            Step::Ask(ask, next) => (ask, next),
        };
        let told = match ask {
            Wanting::Busy => Told::Busy(busy),
            Wanting::Name { .. } => Told::Name(name.to_owned()),
            Wanting::Resolve(path) => Told::Path(HostPath::new(vec![path.as_str().into()])),
            Wanting::Memory(_) | Wanting::Resource { .. } | Wanting::Read(_) => {
                reads = reads.saturating_add(1);
                Told::Bytes(Err(Unread::Missing))
            }
            Wanting::Scheme { .. } => Told::Scheme(scheme.map(str::to_owned)),
            Wanting::Stop | Wanting::Wait(_) => Told::Done,
            Wanting::Play { .. } => Told::Played(None),
        };
        step = PlaySound::<false, PlayArgs>::resume((), next, told).ok()?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_missing_sound_falls_back(flags in 0_u32..0x40_0000, scheme in proptest::option::of("[a-z]{0,3}")) {
        let Some((answer, reads)) = run(flags, "x", scheme.as_deref(), false) else { return Err(TestCaseError::fail("止まった")) };
        // 読めた音が無いので、名前の音と既定の音を、それぞれ拡張子を足した形まで読む。
        prop_assert!(reads <= 4);
        prop_assert!(answer.value <= 1);
    }
}

#[test]
fn a_name_without_extension_gets_wav() {
    assert_eq!(extended("a.b\\ding"), Some(String::from("a.b\\ding.wav")));
    assert_eq!(extended("ding.wav"), None);
}

#[test]
fn a_missing_file_reports_the_path_while_a_sound_plays() {
    let error = |busy| run(0x0002_0002, "x", None, busy).map(|(answer, _)| answer.error);
    assert_eq!(error(false), Some(Some(WinError::FILE_NOT_FOUND)));
    assert_eq!(error(true), Some(Some(WinError::PATH_NOT_FOUND)));
}
