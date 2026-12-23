//! 組を直に持つ型の写しと、閉包の選り分けの続きと、借りた切れ端の型紙と、注釈の配列の長さ。体験版 4907 の API を足したときに
//! Flux が止まった形。
//!
//! - 組を直に持つ欄のある型へ `Clone` だけを導く (`enum Op { Text((i64, i64), Vec<u8>) }`): 組の写しは組み込みの実装で、
//!   flux-middle の builtin_assoc_refts.rs が「invalid builtin assoc reft .. cloned」で止まった (コントロールの描き方、
//!   gdi32/look.rs)。写さないなら導かず、写すなら組を名前のある型にする。`Copy` も導けば値の写しになり止まらない。
//! - 組の引数をそのまま写す (`fn load(name: (u32, Key)) { .. name.clone() .. }`): 同じ builtin_assoc_refts.rs で止まった (アクセラレータの表の
//!   資源、accel/table.rs)。要る欄だけを写す (`(name.0, name.1.clone())`)。
//! - `skip_while` の後に閉包の `take_while` か `skip` を続ける: flux-infer の projections.rs が「impossible case reached」で
//!   止まった (build/acm.rs、build/dxfont.rs)。for 文と break で書く。
//! - skip した残りの写しを閉包の take_while で切る (`logfont.iter().skip(28).copied().take_while(|byte| *byte != 0)`): 同じく
//!   projections.rs が E0999 で止まった (書体の名前、user32/richedit/text.rs)。for 文と break で書く。
//! - 組の形の閉包の filter の後に、組の形の閉包の map か fold を同じ行で続ける: 同じく projections.rs で止まった
//!   (字の点を並べる、gdi32/text/draw.rs。成分の入れ替え、d3d9/validator/rules.rs)。for 文と if で書く。
//! - 整数の範囲を閉包の filter で絞り、閉包の fold で畳む (`(0u16..4).filter(|rc| ..).fold(0, |up, rc| ..)`): 同じく projections.rs で
//!   止まった (丸めの方向のビット、sake-wasm の effect/x87/extended.rs)。for 文と if で書く。
//! - 閉包の filter の後か次の行に閉包の min_by_key か max_by_key を続ける: 同じく projections.rs で止まった (最も近い画素の形式、
//!   sake-gl の format.rs)。for 文と if で書く。
//! - 配列を返す閉包の flat_map の後に閉包の filter を続ける (`(0..N).flat_map(|n| [A(n), B(n)]).filter(|key| ..)`): 同じく
//!   projections.rs で止まった (状態のブロックの覚える番号、d3d9/block.rs)。for 文と if で書く。
//! - 組の中で借りた切れ端を配列の型紙で分ける (`let Some((tail, [0xCC, 0xCC])) = bytes.split_first_chunk::<9>()`、
//!   `(Some(words), Some([UNTOUCHED, UNTOUCHED])) =>`): flux-refineck の type_env.rs が「unexpected type with free vars」で
//!   止まった (build/dxfont.rs、build/d3d9.rs)。名前で受けて `==` で比べる。
//! - 注釈の配列の長さを数字で書き、関数の型は定数の名前で書く: E0999 で止まった (d3d9/adapter.rs)。`[u32; _]` と書く。

use syn::visit::Visit;
use syn::{Attribute, Expr, ExprMethodCall, Fields, FnArg, Ident, ItemEnum, ItemFn, ItemStruct, Pat, Type};

use crate::Report;

/// `path` の `text` に、この節の形があれば報告する。
pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    let lines: Vec<&str> = text.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let number = at.saturating_add(1);
        if skipped_then_taken(line) {
            report.add(path, number, "skip_while の後に take_while か skip を続けると Flux が ICE で止まる (impossible case reached。for 文と break で書く)");
        }
        if line.split_once(".skip(").is_some_and(|(_, rest)| rest.contains(").copied().take_while(|")) {
            report.add(path, number, "skip の後の copied に閉包の take_while を続けると Flux が止まる (E0999。for 文と break で書く)");
        }
        if filtered_tuples(line) {
            report.add(path, number, "組の形の閉包の filter の後に組の形の閉包の map か fold を続けると Flux が ICE で止まる (impossible case reached。for 文と if で書く)");
        }
        if folded_range(line) {
            report.add(path, number, "整数の範囲を閉包の filter で絞って fold で畳むと Flux が ICE で止まる (impossible case reached。for 文と if で書く)");
        }
        if filtered_extreme(line, lines.get(number)) {
            report.add(path, number, "閉包の filter の後に閉包の min_by_key か max_by_key を続けると Flux が ICE で止まる (impossible case reached。for 文と if で書く)");
        }
        if spread_then_filtered(line) {
            report.add(path, number, "配列を返す閉包の flat_map の後に閉包の filter を続けると Flux が ICE で止まる (impossible case reached。for 文と if で書く)");
        }
        if nested_slice(line) {
            report.add(path, number, "組の中で借りた切れ端を配列の型紙で分けると Flux が ICE で止まる (unexpected type with free vars。名前で受けて == で比べる)");
        }
        if literal_length(line, lines.iter().skip(number).take(3)) {
            report.add(path, number, "関数の型の配列の長さが定数の名前なのに注釈に数字で書くと Flux が止まる (E0999。`[u32; _]` と書く)");
        }
    }
    if !text.contains("Clone") && !text.contains(".clone()") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Copies { path, report }.visit_file(&file);
    }
}

/// `skip_while` の後に `take_while` か `skip` を続ける行か。
fn skipped_then_taken(line: &str) -> bool {
    line.split_once(".skip_while(|").is_some_and(|(_, rest)| rest.contains(".take_while(|") || rest.contains(".skip("))
}

/// 組の形の閉包の filter の後に、組の形の閉包の map か fold を続ける行か。変数へ直に付く filter は `Option` のもので、止まらない。
fn filtered_tuples(line: &str) -> bool {
    line.split_once(".filter(|(").is_some_and(|(from, rest)| from.ends_with(')') && (rest.contains(".map(|(") || rest.contains(".fold(")))
}

/// 整数の範囲を閉包の filter で絞り、同じ行で fold で畳む行か。
fn folded_range(line: &str) -> bool {
    line.split_once(").filter(|").is_some_and(|(from, rest)| from.rsplit_once('(').is_some_and(|(_, range)| range.contains("..")) && rest.contains(".fold("))
}

/// 閉包の filter の後、同じ行か次の行 `next` で、閉包の min_by_key か max_by_key を続ける行か。
fn filtered_extreme(line: &str, next: Option<&&str>) -> bool {
    let extreme = |rest: &str| rest.contains(".min_by_key(|") || rest.contains(".max_by_key(|");
    line.split_once(".filter(|").is_some_and(|(_, rest)| extreme(rest) || next.is_some_and(|next| extreme(next)))
}

/// 配列を返す閉包の flat_map の後に、閉包の filter を続ける行か。
fn spread_then_filtered(line: &str) -> bool {
    line.split_once(".flat_map(|").and_then(|(_, rest)| rest.split_once("| [")).is_some_and(|(_, rest)| rest.contains("]).filter(|"))
}

/// 組の中の借りた切れ端を配列の型紙で分ける行か。
fn nested_slice(line: &str) -> bool {
    let body = line.trim_start();
    let bound = body.strip_prefix("let Some((").and_then(|rest| rest.split_once(")) = ")).is_some_and(|(pattern, _)| pattern.contains(", [") || pattern.starts_with('['));
    let arm = body.starts_with('(') && body.split_once("=>").is_some_and(|(pattern, _)| pattern.contains("Some(["));
    bound || arm
}

/// 注釈の行の配列の長さが数字で、続く関数の型の同じ順の長さが定数の名前か。
fn literal_length<'a>(line: &str, mut after: impl Iterator<Item = &'a &'a str>) -> bool {
    if !line.contains("#[flux_rs::") {
        return false;
    }
    let digits = |length: &str| length.bytes().all(|byte| byte.is_ascii_digit());
    let named = |length: &str| length.len() > 1 && length.bytes().all(|byte| byte.is_ascii_uppercase() || byte == b'_');
    after.find(|next| next.contains("fn ")).is_some_and(|next| lengths(line).zip(lengths(next)).any(|(noted, real)| digits(noted) && named(real)))
}

/// 行の配列の型の長さの並び。
fn lengths(line: &str) -> impl Iterator<Item = &str> {
    line.split("; ").skip(1).filter_map(|rest| rest.split_once(']')).map(|(length, _)| length).filter(|length| !length.is_empty())
}

struct Copies<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl Copies<'_> {
    fn declared<'f>(&mut self, name: &Ident, attrs: &[Attribute], mut fields: impl Iterator<Item = &'f Fields>) {
        if clones_only(attrs) && fields.any(|fields| fields.iter().any(|field| matches!(&field.ty, Type::Tuple(tuple) if !tuple.elems.is_empty()))) {
            self.report.add(self.path, name.span().start().line, "組を直に持つ型へ Clone だけを導くと Flux が ICE で止まる (invalid builtin assoc reft cloned。写さないなら導かず、写すなら組を名前のある型にする)");
        }
    }
}

impl<'ast> Visit<'ast> for Copies<'_> {
    fn visit_item_enum(&mut self, node: &'ast ItemEnum) {
        self.declared(&node.ident, &node.attrs, node.variants.iter().map(|variant| &variant.fields));
        syn::visit::visit_item_enum(self, node);
    }

    fn visit_item_struct(&mut self, node: &'ast ItemStruct) {
        self.declared(&node.ident, &node.attrs, std::iter::once(&node.fields));
        syn::visit::visit_item_struct(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        let mut found = CopiedNames::default();
        found.visit_block(&node.block);
        let tuples = node.sig.inputs.iter().filter_map(tuple_argument);
        for name in tuples.filter(|name| found.0.contains(name)) {
            self.report.add(self.path, node.sig.ident.span().start().line, format!("組の引数 {name} をそのまま写すと Flux が ICE で止まる (invalid builtin assoc reft cloned。要る欄だけを写す)"));
        }
        syn::visit::visit_item_fn(self, node);
    }
}

/// 組か、組への参照の引数の名前。
fn tuple_argument(input: &FnArg) -> Option<&Ident> {
    let FnArg::Typed(typed) = input else { return None };
    let Pat::Ident(name) = &*typed.pat else { return None };
    let ty = if let Type::Reference(reference) = &*typed.ty { &*reference.elem } else { &*typed.ty };
    matches!(ty, Type::Tuple(tuple) if !tuple.elems.is_empty()).then_some(&name.ident)
}

/// `.clone()` で写す変数の名前。
#[derive(Default)]
struct CopiedNames<'ast>(Vec<&'ast Ident>);

impl<'ast> Visit<'ast> for CopiedNames<'ast> {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if node.method == "clone"
            && let Expr::Path(path) = &*node.receiver
        {
            self.0.extend(path.path.get_ident());
        }
        syn::visit::visit_expr_method_call(self, node);
    }
}

/// `Clone` を導き、`Copy` を導かない属性か。
fn clones_only(attrs: &[Attribute]) -> bool {
    let (mut clone, mut copy) = (false, false);
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
        let read = attr.parse_nested_meta(|meta| {
            clone |= meta.path.is_ident("Clone");
            copy |= meta.path.is_ident("Copy");
            Ok(())
        });
        if read.is_err() {
            return false;
        }
    }
    clone && !copy
}

const CLONED: &str = "\n#[derive(Clone, Debug)]\nenum Broken {\n    Text((i64, i64), Vec<u8>),\n}\n";
const SKIPPED: &str = "\nfn broken(text: &str) -> Vec<&str> { text.lines().skip_while(|line| *line != \"a\").skip(1).collect() }\n";
const COPIED: &str = "\nfn broken(face: &[u8]) -> Vec<u8> { face.iter().skip(28).copied().take_while(|byte| *byte != 0).collect() }\n";
const FOLDED: &str = "\nfn broken(rows: &[(u32, u32)]) -> u32 { rows.iter().filter(|(a, _)| *a != 0).fold(0, |sum, (_, b)| sum | b) }\n";
const RANGED: &str = "\nfn broken(set: u8) -> u8 { (0u8..8).filter(|mm| set & bit(*mm) != 0).fold(0, |sum, mm| sum | mm) }\n";
const NEAREST: &str = "\nfn broken(numbers: &[u32]) -> Option<&u32> {\n    numbers.iter()\n        .filter(|number| **number != 0)\n        .min_by_key(|number| number.count_ones())\n}\n";
const SPREAD: &str = "\nfn broken() -> Vec<Key> { (0..FLOATS).flat_map(|at| [Key::VertexFloat(at), Key::PixelFloat(at)]).filter(|key| key.known()).collect() }\n";
const SLICED: &str = "\nfn broken(bytes: &[u8]) -> bool {\n    let Some((_, [0xCC, 0xCC])) = bytes.split_first_chunk::<9>() else { return false };\n    true\n}\n";
const NUMBERED: &str = "\n#[flux_rs::spec(fn(u32) -> Option<[u32; 76]>)]\nfn broken(at: u32) -> Option<[u32; CAPS]> { None }\n";

/// 自己試験: 資源の名前の組の引数をそのまま写す。
pub(super) fn argument(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/user32/accel/table.rs", |text| text.replace("name: (name.0, name.1.clone())", "name: name.clone()"));
}

/// 自己試験: コントロールの描き方に、組を直に持つ写せる列挙を足す。
pub(super) fn cloned(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi32/look.rs", CLONED);
}

/// 自己試験: 実機の出力の節を skip_while と skip で読む。
pub(super) fn skipped(repo: &mut crate::Repo) {
    repo.append("crates/sake/build/dxfont.rs", SKIPPED);
}

/// 自己試験: 書体の名前を写しの take_while で切る。
pub(super) fn copied(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/richedit/text.rs", COPIED);
}

/// 自己試験: 成分の入れ替えを filter と fold で集める。
pub(super) fn folded(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/validator/rules.rs", FOLDED);
}

/// 自己試験: MM の番号の範囲を filter と fold で畳む。
pub(super) fn ranged(repo: &mut crate::Repo) {
    repo.append("crates/sake-wasm/src/tier/mmx.rs", RANGED);
}

/// 自己試験: 状態のブロックの覚える定数の番号を、flat_map と filter で集める。
pub(super) fn spread(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/block.rs", SPREAD);
}

/// 自己試験: TEXTMETRICA の終わりを配列の型紙で分ける。
pub(super) fn nested(repo: &mut crate::Repo) {
    repo.append("crates/sake/build/dxfont.rs", SLICED);
}

/// 自己試験: 能力の表の注釈の長さを数字で書く。
pub(super) fn numbered(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/adapter.rs", NUMBERED);
}

/// 自己試験: 画素の形式に、選り分けて最も近い番号を選ぶ関数を足す。
pub(super) fn nearest(repo: &mut crate::Repo) {
    repo.append("crates/sake-gl/src/format.rs", NEAREST);
}

#[cfg(test)]
mod tests {
    use super::{CLONED, COPIED, FOLDED, NUMBERED, RANGED, SKIPPED, SLICED, check};
    use crate::Report;

    #[test]
    fn only_the_shapes_flux_stops_on_are_reported() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        for broken in [CLONED, COPIED, FOLDED, NUMBERED, RANGED, SKIPPED, SLICED] {
            assert_eq!(count(broken), 1, "{broken}");
        }
        assert_eq!(count(&CLONED.replace("Clone, ", "Clone, Copy, ")), 0);
        assert_eq!(count(&CLONED.replace("Clone, ", "")), 0);
        assert_eq!(count(&CLONED.replace("(i64, i64)", "Option<(i64, i64)>")), 0);
        assert_eq!(count(&SKIPPED.replace(".skip(1)", "")), 0);
        assert_eq!(count(&COPIED.replace(".copied()", "")), 0);
        assert_eq!(count(&COPIED.replace(".skip(28)", "")), 0);
        assert_eq!(count(&FOLDED.replace(".filter(|(a, _)| *a != 0)", "")), 0);
        assert_eq!(count(&RANGED.replace(".fold(0, |sum, mm| sum | mm)", ".count()")), 0);
        assert_eq!(count(super::SPREAD), 1);
        assert_eq!(count(&super::SPREAD.replace(".filter(|key| key.known())", "")), 0);
        assert_eq!(count("fn ok() { written.filter(|(_, flags)| *flags == 1).map(|(lazy, _)| lazy) }"), 0);
        assert_eq!(count("#[flux_rs::spec(fn([u32; 7], [u8; _]))]\nfn ok(a: [u32; 7], b: [u8; LEN]) {}"), 0);
        assert_eq!(count(&SLICED.replace("[0xCC, 0xCC]", "past")), 0);
        assert_eq!(count(&NUMBERED.replace("76", "_")), 0);
        assert_eq!(count(&NUMBERED.replace("CAPS", "76")), 0);
        assert_eq!(count("fn bad() { \n(Some(words), Some([A, B])) => 1,\n }"), 1);
    }
}
