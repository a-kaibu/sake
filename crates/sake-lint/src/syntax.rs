//! 構文木と字句の列で見る、ファイルの事実。
//!
//! 行の文字列で探すと、コメントの中の語を書いた事として数え、別名 (`use std as platform`)、
//! マクロ (`println!`)、行をまたぐ宣言 (型を次の行に書いた static)、条件付きの属性
//! (`cfg_attr(.., allow(..))`) を見落とす。ここでは syn の構文木と proc-macro2 の字句の列から、
//! 別名を解いた道筋・呼んだマクロ・可変な大域の状態・lint を黙らせる属性 を集める。

use std::str::FromStr;

use proc_macro2::TokenStream;
use syn::visit::Visit;

use crate::Unreadable;
use crate::dup::{Unit, units};
use crate::orphans::{Declared, declared};

mod collect;
mod names;
mod shapes;
mod tokens;

#[cfg(test)]
mod tests;

use collect::Collect;
use names::{Names, interior_types, resolve};
use tokens::fallbacks;

pub(crate) use tokens::{silencing_attributes, tokens};

/// 可変な大域の状態の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Global {
    /// プロセスの全てのスレッドが共有する (static mut、内部可変の型の static)。並べて走る試験が互いに見る。
    Process,
    /// スレッドごと (thread_local!)。
    Thread,
}

/// 値が無いときの代わりの値の選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fallback {
    /// 理由を書かない標準のメソッド (`unwrap_or` など) の名前。
    Unexplained(String),
    /// `Result` の失敗を捨ててから理由を書いた (`.ok().absent(..)`)。
    Dropped,
    /// Windows の記録の名前 (`Absent::Windows("NAME")`)。
    Golden(String),
}

/// 一つのファイルの事実。行は 1 始まり。
#[derive(Debug, Default)]
pub(crate) struct Facts {
    /// 別名を解いた道筋 (`platform::fs::read` は `use std as platform` の下で `std::fs::read`)。
    /// use の木の葉と、glob (`std::io::*`) も含む。
    pub(crate) paths: Vec<(usize, String)>,
    /// 呼んだマクロの、別名を解いた道筋。
    pub(crate) macros: Vec<(usize, String)>,
    /// 可変な大域の状態 (static mut、内部可変の型の static、thread_local!) の行と種類。
    pub(crate) globals: Vec<(usize, Global)>,
    /// 呼んだメソッドの行と名前。
    pub(crate) methods: Vec<(usize, String)>,
    /// 外の関数の宣言 (`extern "C" { .. }`) の行。
    pub(crate) foreign: Vec<usize>,
    /// 値が無いときの代わりの値を選ぶ呼び出し (試験の mod の中は除く)。
    pub(crate) fallbacks: Vec<(usize, Fallback)>,
    /// 同じ基本の型の引数を二つ以上取る `pub fn` の行と名前 (試験の mod の中は除く)。
    pub(crate) swappable: Vec<(usize, String)>,
    /// 関数の本体の中の計算 (算術・ビット演算) の行 (試験の mod の中は除く)。
    pub(crate) calculations: Vec<usize>,
    /// 分岐か計算をする `pub fn` の行と名前 (試験の mod の中は除く)。
    pub(crate) deciding: Vec<(usize, String)>,
    /// 重複を比べる単位。
    pub(crate) copies: Vec<Unit>,
    /// 宣言した `mod` と、文字列の `include!`。
    pub(crate) modules: Vec<Declared>,
}

impl Facts {
    /// `text` の事実。
    pub(crate) fn read(text: &str) -> Result<Self, Unreadable> {
        let stream = TokenStream::from_str(text).map_err(|error| Unreadable { line: error.span().start().line, why: error.to_string() })?;
        let file = syn::parse2(stream.clone()).map_err(|error| Unreadable { line: error.span().start().line, why: error.to_string() })?;
        let mut names = Names::default();
        names.visit_file(&file);
        let aliases = names.resolved();
        let interior = interior_types(&names.types, &aliases);
        let mut collect = Collect { aliases: &aliases, interior: &interior, testing: false, body: false, facts: Self::default() };
        collect.facts.paths.extend(names.leaves.iter().map(|(line, path)| (*line, resolve(&aliases, path))));
        collect.visit_file(&file);
        fallbacks(stream, &mut collect.facts.fallbacks);
        Ok(Self { copies: units(&file), modules: declared(&file.items), ..collect.facts })
    }
}

/// 道筋 `path` が `pattern` (区切りごと) の下にあるか。glob (`std::io::*`) は、`pattern` をその中に持てば下にある。
pub(crate) fn reaches(path: &str, pattern: &str) -> bool {
    let under = |path: &str, pattern: &str| path == pattern || path.strip_prefix(pattern).is_some_and(|rest| rest.starts_with("::"));
    under(path, pattern) || path.strip_suffix("::*").is_some_and(|glob| glob.is_empty() || under(pattern, glob))
}
