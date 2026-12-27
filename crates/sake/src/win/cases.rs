//! 実装している関数の、扱わない使い方。DLL ごとの列挙 (`<DLL>Case`) と、どの列挙の値も入る [`Case`]。
//!
//! 理由を自由な文字列で書かないので、同じ理由の書き方が揃う。列挙子の文はその使い方の説明で、実行の終わりを表示するときに使う。
//!
//! 理由を文字列で書くことは型が許さない:
//!
//! ```compile_fail,E0308
//! let _ = sake::end::Unsupported::Api { api: "CreateFileA", case: "自由な文字の理由" };
//! ```

pub use sake_core::end::Case;
pub use sake_kernel32_core::cases::{Kernel32Case, NtdllCase};
pub use sake_ole32_core::cases::Ole32Case;
pub use sake_win16_core::cases::Win16Case;

sake_core::cases! {
    /// プロセスの核 (win 直下) の、扱わない使い方。
    CoreCase {
        InheritFlagNotZeroOrOne = "0 と 1 の他の継承の印",
        MetafileDc = "メタファイルの DC へ描くか問う",
        PseudoHandle = "現在のプロセスまたはスレッドの疑似ハンドル",
        SecurityDescriptorGiven = "セキュリティ記述子の指定",
        UnreadableSecurityAttributes = "読めないセキュリティ属性",
    }
}
