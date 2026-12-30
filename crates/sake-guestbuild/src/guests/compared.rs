//! ゲストの出力と実機の出力の比べ方の欄。

/// 偽のホストの様々な振る舞いで比べる試験の作り方 (guest/guests.toml の behaviors)。
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Behaviors {
    /// 全ての振る舞い。
    #[default]
    Any,
    /// 命令の速さだけは既定のまま (画素にキャレットの点滅が写るゲスト)。
    Paced,
    /// 作らない (一度の実行が重いゲスト)。
    None,
}

impl Behaviors {
    /// `scenarios!` が分ける語。
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Behaviors::Any => "any",
            Behaviors::Paced => "paced",
            Behaviors::None => "none",
        }
    }
}

/// 日本語版 Windows 実機の出力との比べ方 (guest/guests.toml の japanese)。
#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Japanese {
    /// ゲストの出力をそのまま比べる。
    #[default]
    Plain,
    /// 書体を読んだ後の最後のエラーは、実機ではキャッシュの有無で変わる。変わらない値に直した出力と比べる。
    Cached,
    /// 自分を子として起こすゲスト。記憶域の根にも実行ファイルを置く。
    Restarting,
    /// どれかの crate の tests/ が自分で比べる。
    Own,
    /// 実 GPU のドライバーの答え。sake の描き手は Basic Render Driver で、golden の方と比べる。
    Gpu,
}

impl Japanese {
    /// `japanese!` が分ける語 (試験を作らない比べ方は `None`)。
    #[must_use]
    pub const fn word(self) -> Option<&'static str> {
        match self {
            Japanese::Plain => Some("plain"),
            Japanese::Cached => Some("cached"),
            Japanese::Restarting => Some("restarting"),
            Japanese::Own | Japanese::Gpu => None,
        }
    }
}

/// 翻訳した実行で比べるときの ANSI コードページ (guest/guests.toml の translated)。名前は `sake::run::CodePage` と同じ。
#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub enum CodePage {
    /// 932。
    Japanese,
    /// 1252。
    Western,
}
