//! 作品ごとの互換設定 (sake::compat): 当てた実行は、同じ設定を直に渡した実行と同じ出力になる (偽ホスト。`sake` コマンドは
//! sake-cli の試験が確かめる)。形と当て方の性質は sake-run の compat の試験にある。

#[cfg(test)]
mod compat {
    use sake::compat::{Profile, Setting, Workaround};
    use sake::run::{Options, Speakers};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{AUDIO, AUDIO_EXIT};
    use sake_windows::Run;
    use sha2::{Digest, Sha256};

    #[test]
    fn an_applied_profile_runs_like_the_setting_itself() {
        let none = Workaround { setting: Setting::Speakers(Speakers::None), reason: "r".into(), condition: "c".into(), verified: "v".into() };
        let profile = Profile { title: "音声のゲスト".into(), sha256: Sha256::digest(AUDIO).into(), workarounds: vec![none] };
        let options = profile.apply(AUDIO, Options::default()).unwrap();
        assert_eq!(options, Options { speakers: Speakers::None, ..Options::default() });
        let mut applied = FakeHost::new(Behavior::default());
        let mut direct = FakeHost::new(Behavior::default());
        let first = applied.run(AUDIO, options);
        let second = direct.run(AUDIO, Options { speakers: Speakers::None, ..Options::default() });
        assert_eq!(first, second);
        assert_eq!(first.end, sake::end::End::Exited { code: AUDIO_EXIT, exception: None });
        assert_eq!(applied.stdout(), direct.stdout());
    }
}
