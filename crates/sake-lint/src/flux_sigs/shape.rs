//! 規則 `flux-signed` の、注釈の字面と関数の型の形を比べる部分 (道・配列の長さ・引数の数・名前の無い総称)。

use std::collections::BTreeSet;

use syn::visit::Visit;

/// 型の字面に現れる配列の長さ (`[u32; FIELDS]` の `FIELDS`) を、空白を除いて現れた順に集める。
pub(super) fn lengths(types: &str) -> Vec<String> {
    types.split(';').skip(1).map(|rest| rest.split(']').next().unwrap_or_default().replace(' ', "")).collect()
}

/// 注釈の長さが関数の長さと Flux の見る構造で同じか。`_` はどの長さとも同じ、数どうしは値 (`124` と `0x7c`) で比べ、
/// 名前は同じ名前とだけ同じ。数が違う (関数が配列を `type Requested = [u32; 6]` のような別名で書いた) ときは、
/// Flux が別名を開いて読むので並びを比べられず、同じとみなす。
pub(super) fn same_lengths(written: &[String], real: &[String]) -> bool {
    let value = |text: &str| text.strip_prefix("0x").map_or_else(|| text.parse::<u64>().ok(), |hex| u64::from_str_radix(hex, 16).ok());
    written.len() != real.len()
        || written.iter().zip(real).all(|(spec, sig)| spec == "_" || spec == sig || value(spec).is_some_and(|a| value(sig) == Some(a)))
}

/// 関数の型の道 (`kome :: Instant` を `kome::Instant` に詰めたもの) を集める。
#[derive(Default)]
struct TypePaths(BTreeSet<String>);

impl<'ast> Visit<'ast> for TypePaths {
    fn visit_path(&mut self, node: &'ast syn::Path) {
        let spelled = node.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::");
        self.0.insert(spelled);
        syn::visit::visit_path(self, node);
    }
}

/// 関数が二つ以上の名前の道 (`kome::Instant`) でしか書かない型を、注釈が道の前を落として最後の名前だけで書いたか。
pub(super) fn unqualified(sig: &syn::Signature, written: &str) -> bool {
    let mut paths = TypePaths::default();
    paths.visit_signature(sig);
    let compact = written.replace(' ', "");
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in compact.char_indices().chain([(compact.len(), ' ')]) {
        let part = c.is_ascii_alphanumeric() || c == '_';
        match (part, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                let after_path = compact.get(..from).is_some_and(|before| before.ends_with("::"));
                let followed_by_path = compact.get(at..).is_some_and(|rest| rest.starts_with("::"));
                if !after_path && !followed_by_path {
                    words.push(compact.get(from..at).unwrap_or_default().to_owned());
                }
                start = None;
            }
            _ => {}
        }
    }
    words.iter().any(|word| {
        let tail = format!("::{word}");
        !paths.0.contains(word) && paths.0.iter().any(|path| path.ends_with(&tail))
    })
}

/// `impl Trait` の引数を、注釈 (空白を除いた字句) が `_` で書いていないか、字面の同じ `impl Trait` の引数が二つあるか。
pub(super) fn opaque(sig: &syn::Signature, compact: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut count = 0_usize;
    for input in &sig.inputs {
        let syn::FnArg::Typed(typed) = input else { continue };
        let written = quote::ToTokens::to_token_stream(&typed.ty).to_string();
        if written.split(' ').any(|word| word == "impl") {
            count = count.saturating_add(1);
            if !seen.insert(written) {
                return true;
            }
        }
    }
    // 引数の `_` は括弧か `,` に挟まれ、配列の長さの `_` は `;` の後に来る。
    let blanks = compact.split(['(', ',', ')']).filter(|word| *word == "_").count();
    blanks < count
}

/// 注釈の中身 (`fn(a, (b, c)) -> d` か `fn[n: int](..)` の字句の列) の、最初の深さ 0 の括弧の中の引数の数。
/// 括弧・角括弧・波括弧・山括弧 (`->` の `>` は除く) の中の `,` は数えない。括弧が無ければ `None`。
pub(super) fn written_arity(written: &str) -> Option<usize> {
    let (_, after) = written.split_once("fn")?;
    let mut depth = 0usize;
    let mut started = false;
    let mut count = 0usize;
    let mut filled = false;
    let mut previous = ' ';
    for c in after.chars() {
        let arrow = c == '>' && previous == '-';
        previous = c;
        match c {
            '(' | '[' | '{' | '<' => {
                if started && depth == 1 {
                    filled = true;
                }
                if c == '(' && depth == 0 {
                    started = true;
                }
                depth = depth.saturating_add(1);
            }
            ')' | ']' | '}' | '>' if !arrow => {
                depth = depth.saturating_sub(1);
                if started && depth == 0 {
                    return Some(count.saturating_add(usize::from(filled)));
                }
            }
            ',' if started && depth == 1 => {
                count = count.saturating_add(usize::from(filled));
                filled = false;
            }
            _ if started && depth == 1 && !c.is_whitespace() => filled = true,
            _ => {}
        }
    }
    None
}
