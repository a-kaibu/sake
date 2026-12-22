//! クリップボードの関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// クリップボードの、扱わない使い方。
    ClipboardCase, Clipboard {
        DelayedWithoutOwner = "持ち主のいないクリップボードの遅い描画",
        Locale = "1252 と 932 の他の地域か、読めない CF_LOCALE の文字の変換",
        OtherProcess = "別のプロセスの置いたクリップボードの中身",
        Picture = "クリップボードの画像か GDI の手か表示用の形式",
        ShortText = "2 バイトより短い CF_UNICODETEXT",
        ThreadEnded = "見る窓か知らせる窓があるときに、クリップボードの中身を変えたスレッドの終わり",
        UnmeasuredChar = "変換先のコードページにそのままの字の無い文字の、クリップボードの変換",
    }
}
