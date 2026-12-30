//! build.rs が Windows 実機の golden からミキサーの表を作る前の確かめ (crates/sake-winmm-core/build/)。

#[cfg(test)]
#[path = "../build/mixer.rs"]
pub mod mixer;

#[cfg(test)]
mod tables {
    /// Windows 実機のミキサーの golden。
    const MIXER: &str = include_str!("../../../guest/mixer.golden");

    /// 測ったミキサーからは表を作り、名前の 0 の後ろを Windows が書いた golden (sake はそこを書かない) は拒む。
    #[test]
    fn the_mixer_table_refuses_names_windows_wrote_past_the_nul() {
        assert!(super::mixer::generate(MIXER).is_ok());
        let written = MIXER.replacen("short=\"Volume\" rest=0x000000ccx0x00000009", "short=\"Volume\" rest=0x00000000x0x00000009", 1);
        assert_ne!(written, MIXER);
        let refused = super::mixer::generate(&written);
        assert!(refused.as_ref().is_err_and(|error| error.contains("0 の後ろを Windows が書いている")), "{refused:?}");
    }
}
