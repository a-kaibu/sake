//! version の版の情報の計算。
//!
//! この crate は `sake` を引かない。版の情報の資源のバイトと番号から答えを作り、ゲストのメモリは sake-winapi の口だけで読み書きし、
//! ファイルの中身は土台に頼む ([`sake_winfiles::whole::ReadWhole`])。

// Flux の標準ライブラリの篩型 (理由は crates/sake/src/lib.rs)。
#[cfg(flux)]
extern crate flux_core;

pub mod answers;
pub mod calls;
pub mod files;
pub mod places;
pub mod tree;

/// GetFileVersionInfo が資源の後ろに書き、VerQueryValueA の文字の値が確かめる印。
pub const SIGNATURE: [u8; 4] = *b"FE2X";

sake_core::cases! {
    /// version の、扱わない使い方。
    VersionCase {
        BrokenVersionInfo = "壊れた版の情報",
        BufferSizeMismatch = "資源より大きく全ての大きさと違う入れ物",
        TruncatingBuffer = "64 バイトより大きく資源より小さい入れ物か、W 版の資源より小さい入れ物 (Windows は木を縮めて成功する。縮め方は測っていない)",
        BufferWithoutFe2x = "印 FE2X の無い入れ物",
        EmptyOrNonAsciiValue = "空か ASCII でない文字の値",
        InvalidName = "誤りのある名前",
        LongOrNonAsciiPath = "長いか ASCII でない道筋",
        NotExecutable = "実行ファイルでないファイル",
        UnmeasuredLanguage = "画面の言語が英語でなく、版の情報の言語の選び方が英語に落ちるかで変わる実行ファイル (Windows で測っていない)",
        NullBuffer = "NULL の入れ物",
        UnopenableFile = "開けないファイル",
        UnreadableBuffer = "読めない入れ物",
        UnreadableVersionInfo = "読めない版の情報",
        UnwritableBuffer = "書けない入れ物",
        UnwritableHandleOut = "書けないハンドルの出力",
        UnwritableLengthOut = "書けない長さの出力",
        UnwritableValueOut = "書けない値の出力",
        ValuePosition = "値の位置",
        VersionInfoTooLarge = "大きすぎる版の情報",
        VersionSizeMismatch = "資源の大きさと長さの違う版の情報",
    }
}
