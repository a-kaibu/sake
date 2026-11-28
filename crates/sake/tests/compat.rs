//! 作品ごとの互換設定 (sake::compat)。
//!
//! - 形の性質試験: 任意の互換設定は書いて読むと同じ値に戻る。
//! - 断る形: 欄が足りない・重なる・知らない・空、知らない設定、同じ設定の二つの回避策、形の違う
//!   SHA-256、[target] より前の回避策は、その理由で断る。
//! - 当て方: 対象の実行ファイルにだけ当て、違う実行ファイル (任意のバイト列) には当てない。当てた
//!   実行は、同じ設定を直に渡した実行と同じ出力になる (偽ホストと `sake` コマンド)。

#[cfg(test)]
mod compat {
    use std::process::Command;

    use proptest::prelude::*;
    use sake::compat::{CompatError, NotTarget, Profile, Setting, Workaround};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, Speakers, run};
    use sake_testkit::{AUDIO, AUDIO_EXIT};
    use sha2::{Digest, Sha256};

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
            (document(&format!("title = \"t\"\nsha256 = \"{}\"", SHA.to_uppercase()), &[]), "sha256 が小文字の 16 進 64 桁でない"),
            (document("title = \"t\"", &[]), "[target] に title と sha256 が要る"),
            (format!("[[workaround]]\n{FULL}"), "[target] より前の回避策"),
        ];
        for (text, reason) in cases {
            let parsed = Profile::parse(&text);
            assert!(matches!(parsed, Err(CompatError { reason: found, .. }) if found == reason), "{text}\n=> {parsed:?}");
        }
        assert!(Profile::parse(&document(&target, &[FULL])).is_ok());
    }

    fn sha_of(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn audio_profile() -> String {
        document(&format!("title = \"音声のゲスト\"\nsha256 = \"{}\"", sha_of(AUDIO)), &[FULL])
    }

    /// 当てた実行は、同じ設定を直に渡した実行と同じ。
    #[test]
    fn an_applied_profile_runs_like_the_setting_itself() {
        let profile = Profile::parse(&audio_profile()).unwrap();
        let options = profile.apply(AUDIO, Options::default()).unwrap();
        assert_eq!(options, Options { speakers: Speakers::None, ..Options::default() });
        let mut applied = FakeHost::new(Behavior::default());
        let mut direct = FakeHost::new(Behavior::default());
        let first = run(&mut applied, AUDIO, options);
        let second = run(&mut direct, AUDIO, Options { speakers: Speakers::None, ..Options::default() });
        assert_eq!(first, second);
        assert_eq!(first.end, sake::end::End::Exited { code: AUDIO_EXIT, exception: None });
        assert_eq!(applied.stdout(), direct.stdout());
    }

    /// `sake run --compat` は対象にだけ当て、違う実行ファイルには当てずに止める。
    #[test]
    fn the_command_applies_profiles_only_to_their_target() {
        let dir = std::env::temp_dir().join(format!("sake-compat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("audio.exe"), AUDIO).unwrap();
        std::fs::write(dir.join("other.exe"), [AUDIO, b"x"].concat()).unwrap();
        std::fs::write(dir.join("audio.compat"), audio_profile()).unwrap();
        let sake = |exe: &str, extra: &[&str]| Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join(exe)).arg("--compat").arg(dir.join("audio.compat")).args(extra).output().unwrap();
        let applied = sake("audio.exe", &[]);
        let direct = Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join("audio.exe")).args(["--speakers", "none"]).output().unwrap();
        let other = sake("other.exe", &[]);
        let both = sake("audio.exe", &["--speakers", "virtual"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(applied.stdout, direct.stdout);
        assert_eq!(applied.status.code(), Some(i32::try_from(AUDIO_EXIT).unwrap()));
        assert_eq!(other.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&other.stderr).contains("対象 (sha256) と違う"));
        assert_eq!(both.status.code(), Some(2));
    }
}
