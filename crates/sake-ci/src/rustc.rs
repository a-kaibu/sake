//! crate sake の rustc の旗。
//!
//! cargo は `RUSTC_WRAPPER` を、rustc か clippy-driver と引数の前に付けて起こす。sake は一つの crate で、作るときの前半は一つのスレッドだけで動いていた
//! (User に欄を一つ足す PR の作り直しが、手元で 102 秒から 76 秒になる)。結果は変わらないので、`-Z` の旗を cargo の鍵には入れない。旗を許すのは crate
//! sake にだけ: `RUSTC_BOOTSTRAP=1` を環境に置くと、依存の build.rs が nightly と見なして別のコードを選ぶ。

/// 検査を並べるスレッドの数。
const THREADS: &str = "-Zthreads=4";

/// 旗を足すコンパイル。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sake {
    /// rustc でライブラリを作る。
    Library,
    /// feature `unit`: 単体試験 (`cfg(test)`) もライブラリの中に作り、sake をコンパイルするのを一度にする (crates/sake-unit、76 秒から 40 秒)。
    ///
    /// linkme の一覧はリンカの節の名前を書くので、`unsafe_code` を禁じる表の下では検査の強さを下げる。製品の形は clippy が同じ表で検査する。
    /// LLVM の最適化なしで作る (`sake-ci test`) ので、小さい関数の展開を rustc の中でする (試験の実行が 75 秒から 56 秒になり、作る時間は変わらない)。
    Unit,
    /// clippy で単体試験の形を検査する。
    LintedTests,
    /// clippy の検査のうち、ライブラリの形。
    ///
    /// 単体試験の形はライブラリの源を全て含むので、clippy の規則はそちらだけで見て、こちらは rustc の警告 (使われない関数など) だけを見る。
    /// `cfg(not(test))` の源は規則に見えない所になるので、足さない。
    LintedLibrary,
}

impl Sake {
    /// `command` (コンパイラと引数) が crate sake のものなら、その形。
    #[must_use]
    pub fn of(command: &[&str]) -> Option<Self> {
        let [compiler, args @ ..] = command else { return None };
        let pair = |name: &str, value: &str| args.windows(2).any(|pair| *pair == [name, value]);
        if !pair("--crate-name", "sake") {
            return None;
        }
        let clippy = std::path::Path::new(compiler).file_stem().is_some_and(|name| name == "clippy-driver");
        let library = args.iter().any(|arg| arg.replace('\\', "/") == "crates/sake/src/lib.rs");
        Some(match (clippy && library, args.contains(&"--test")) {
            (true, true) => Self::LintedTests,
            (true, false) => Self::LintedLibrary,
            (false, _) if pair("--cfg", "feature=\"unit\"") => Self::Unit,
            (false, _) => Self::Library,
        })
    }

    /// 足す引数。
    #[must_use]
    pub const fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Library | Self::LintedTests => &[THREADS],
            Self::Unit => &[THREADS, "-Zinline-mir=yes", "-Zmir-opt-level=2", "--cfg", "test", "--cap-lints", "allow"],
            Self::LintedLibrary => &[THREADS, "-D", "warnings"],
        }
    }

    /// 走らせるコマンド。clippy-driver の次の引数は rustc の道筋なので、外せばそのまま rustc になる。
    #[must_use]
    pub fn compiler<'a, 'b>(self, command: &'b [&'a str]) -> &'b [&'a str] {
        if self == Self::LintedLibrary { command.get(1..).unwrap_or(command) } else { command }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sake_gets_flags() {
        let of = |text: &str| Sake::of(&text.split(' ').collect::<Vec<_>>());
        assert_eq!(of("/bin/rustc --crate-name sake crates/sake/src/lib.rs"), Some(Sake::Library));
        assert_eq!(of("/bin/rustc --crate-name sake crates/sake/src/lib.rs --cfg feature=\"unit\""), Some(Sake::Unit));
        assert_eq!(of("/bin/rustc --crate-name sake_mem --cfg feature=\"unit\""), None);
        assert_eq!(of("C:\\bin\\rustc.exe --crate-name sake crates\\sake\\src\\lib.rs"), Some(Sake::Library));
        assert_eq!(of("/bin/clippy-driver /bin/rustc --crate-name sake crates/sake/src/lib.rs --test"), Some(Sake::LintedTests));
        assert_eq!(of("/bin/rustc -vV"), None);
        let command = ["/bin/clippy-driver", "/bin/rustc", "--crate-name", "sake", "crates/sake/src/lib.rs"];
        assert_eq!(Sake::of(&command), Some(Sake::LintedLibrary));
        assert_eq!(Sake::LintedLibrary.compiler(&command).first(), Some(&"/bin/rustc"));
    }
}
