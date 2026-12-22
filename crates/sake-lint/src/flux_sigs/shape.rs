//! 規則 `flux-signed` の、注釈の字面と関数の型の形を比べる部分 (道・配列の長さ)。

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
