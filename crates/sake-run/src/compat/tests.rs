//! 互換設定の性質: 任意の互換設定は書いて読むと同じ値に戻り、形の違う文書はその理由で断り、対象の実行ファイルにだけ当てる。
//! 当てた実行が設定を直に渡した実行と同じになることは、sake の試験 `compat` が確かめる。

use proptest::prelude::*;
use sha2::{Digest, Sha256};

use super::{CompatError, NotTarget, Profile, Setting, Workaround};
use crate::options::{Options, Speakers};

/// 欄の文字列 (引用符・バックスラッシュ・日本語を含み、改行を含まず、空白だけではない)。
fn field() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9 \"\\\\ぁ-んア-ン漢字・、。()=#\\[\\]]{0,24}[a-z\"\\\\あ]".prop_map(|text| text)
}

fn setting() -> impl Strategy<Value = Setting> {
    prop_oneof![Just(Setting::Speakers(Speakers::Virtual)), Just(Setting::Speakers(Speakers::None))]
}

fn profile() -> impl Strategy<Value = Profile> {
    let workaround = (setting(), field(), field(), field()).prop_map(|(setting, reason, condition, verified)| Workaround { setting, reason, condition, verified });
    (field(), any::<[u8; 32]>(), prop::option::of(workaround)).prop_map(|(title, sha256, workaround)| Profile { title, sha256, workarounds: workaround.into_iter().collect() })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn profiles_survive_writing_and_reading(profile in profile()) {
        prop_assert_eq!(Profile::parse(&profile.render()), Ok(profile));
    }

    #[test]
    fn other_executables_are_not_targets(profile in profile(), exe in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assume!(Sha256::digest(&exe).as_slice() != profile.sha256);
        prop_assert_eq!(profile.apply(&exe, Options::default()), Err(NotTarget));
    }

    /// 対象の実行ファイルには、回避策の設定がそのまま実行の設定になる。設定は名前と値から戻る。
    #[test]
    fn a_target_takes_the_setting(profile in profile(), setting in setting(), exe in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assert_eq!(Setting::from_names(setting.name(), setting.value()), Some(setting));
        prop_assert_eq!(Setting::from_names(setting.value(), setting.value()), None);
        let Setting::Speakers(speakers) = setting;
        let workaround = Workaround { setting, reason: String::new(), condition: String::new(), verified: String::new() };
        let profile = Profile { sha256: Sha256::digest(&exe).into(), workarounds: vec![workaround], ..profile };
        prop_assert_eq!(profile.apply(&exe, Options::default()), Ok(Options { speakers, ..Options::default() }));
    }
}

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn document(target: &str, workarounds: &[&str]) -> String {
    let mut text = format!("# 試験\n[target]\n{target}\n");
    for workaround in workarounds {
        text.push_str("\n[[workaround]]\n");
        text.push_str(workaround);
    }
    text
}

const FULL: &str = "setting = \"speakers\"\nvalue = \"none\"\nreason = \"r\"\ncondition = \"c\"\nverified = \"v\"\n";

#[test]
fn broken_documents_are_refused_with_the_reason() {
    let target = format!("title = \"t\"\nsha256 = \"{SHA}\"");
    let cases: [(String, &str); 10] = [
        (document(&target, &["setting = \"speakers\"\nvalue = \"none\"\nreason = \"r\"\ncondition = \"c\"\n"]), "回避策に setting・value・reason・condition・verified の全てが要る"),
        (document(&target, &[&FULL.replace("value = \"none\"", "value = \"loud\"")]), "知らない設定か値"),
        (document(&target, &[&FULL.replace("setting = \"speakers\"", "setting = \"screen\"")]), "知らない設定か値"),
        (document(&target, &[&format!("{FULL}note = \"n\"\n")]), "知らないキー"),
        (document(&target, &[&format!("{FULL}reason = \"again\"\n")]), "同じキーが二つある"),
        (document(&target, &[&FULL.replace("reason = \"r\"", "reason = \"  \"")]), "空の値"),
        (document(&target, &[FULL, FULL]), "同じ設定の回避策が二つある"),
        (document(&format!("title = \"t\"\nsha256 = \"{}\"", SHA.to_ascii_uppercase()), &[]), "sha256 が小文字の 16 進 64 桁でない"),
        (document("title = \"t\"", &[]), "[target] に title と sha256 が要る"),
        (format!("[[workaround]]\n{FULL}"), "[target] より前の回避策"),
    ];
    for (text, reason) in cases {
        let parsed = Profile::parse(&text);
        assert!(matches!(parsed, Err(CompatError { reason: found, .. }) if found == reason), "{text}\n=> {parsed:?}");
    }
    assert!(Profile::parse(&document(&target, &[FULL])).is_ok());
}
