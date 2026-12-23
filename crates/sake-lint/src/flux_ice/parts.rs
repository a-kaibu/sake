//! Flux が切れ端の型紙で止まる形: 組にまとめた `if let` の中で、`Some` の中身の切れ端の要素を名前で受けるものと、
//! 切れ端の型紙の要素 (組ならその中) で列挙子の中身を分ける match。

use syn::visit::Visit;
use syn::{ExprLet, ExprMatch, Pat, PatSlice};

use crate::Report;

const WHY: &str = "組にまとめた if let の中で `Some([_, x])` と切れ端の要素を名前で受けると Flux が ICE で止まる (type_env.rs の unexpected type with free vars。get(i) で要素を一つ取り出す)";

const VARIANT_WHY: &str = "切れ端か配列の型紙の要素 (組ならその中) で列挙子や Some の中身を分けると Flux が ICE で止まる (fold_unfold.rs の invalid downcast。切れ端を作る前の値で分けるか、種類と値を別の欄にする)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("Some([") && !text.contains("[(") && !text.contains("[Some(") && !text.split('[').skip(1).any(|tail| tail.split_once("::").is_some_and(|(name, _)| name.bytes().all(|byte| byte.is_ascii_alphanumeric()))) {
        return;
    }
    let Ok(file) = report.parsed(text) else { return };
    let mut found = Parted(Vec::new());
    found.visit_file(&file);
    for (line, why) in found.0 {
        report.add(path, line, why);
    }
}

/// 切れ端の要素を分ける `if let` と match の、行と理由。
struct Parted(Vec<(usize, &'static str)>);

impl<'ast> Visit<'ast> for Parted {
    fn visit_expr_let(&mut self, node: &'ast ExprLet) {
        if let Pat::Tuple(tuple) = &*node.pat
            && tuple.elems.iter().any(names_element)
        {
            self.0.push((node.let_token.span.start().line, WHY));
        }
        syn::visit::visit_expr_let(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if parted_in_slice(node) {
            self.0.push((node.match_token.span.start().line, VARIANT_WHY));
        }
        syn::visit::visit_expr_match(self, node);
    }
}

// match attempts(flags) { [(_, Attempt::Base64(requested))] => .., tries => tries }
// (Base64 の字の選び方、crypt32/decode.rs)
// match (pieces.as_slice(), parts) { ([Piece::Year(year), Piece::Month(month)], _) => .., _ => .. }
// match self.parts { [Some(year), Some(month), day] => .., _ => .. }
// (文字列の日付の部分の並び、oleaut32/variant/change/date/shape.rs)
fn parted_in_slice(node: &ExprMatch) -> bool {
    node.arms.iter().any(|arm| slices(&arm.pat).iter().any(|slice| slice.elems.iter().any(parts_variant)))
}

/// 腕の型紙と、その組の中の、切れ端の型紙 (`|` で並べたものも)。
fn slices(pat: &Pat) -> Vec<&PatSlice> {
    if let Pat::Slice(slice) = pat {
        return vec![slice];
    }
    inner(pat).into_iter().flat_map(slices).collect()
}

/// 要素 (組ならその部分) の型紙が、列挙子の中身を受けるか。
fn parts_variant(pat: &Pat) -> bool {
    if let Pat::TupleStruct(part) = pat {
        return (part.path.segments.len() == 2 || part.path.is_ident("Some")) && !part.elems.is_empty();
    }
    inner(pat).into_iter().any(parts_variant)
}

/// `|` で並べた型紙か組の、一つずつの型紙。
fn inner(pat: &Pat) -> Vec<&Pat> {
    if let Pat::Or(either) = pat {
        either.cases.iter().collect()
    } else if let Pat::Tuple(tuple) = pat {
        tuple.elems.iter().collect()
    } else {
        Vec::new()
    }
}

/// 型紙が `Some([.., 名前, ..])` か。
fn names_element(pat: &Pat) -> bool {
    let Pat::TupleStruct(some) = pat else { return false };
    some.path.is_ident("Some") && some.elems.iter().any(|inner| matches!(inner, Pat::Slice(slice) if slice.elems.iter().any(|elem| matches!(elem, Pat::Ident(_)))))
}

/// 自己試験: UUID の文字列を写す所で、隣り合う二つの字の後ろを切れ端の型紙で受ける。
pub(super) fn paired(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/ole32/guidtext.rs", |text| {
        text.replacen("Some(unit)) = (text.get_mut(at), braced.get(at.saturating_add(1)))", "Some([_, unit])) = (text.get_mut(at), braced.get(at..at.saturating_add(2)))", 1)
    });
}

/// 自己試験: UUID の文字列を波括弧の中へ、`..=` の範囲の get_mut で写す。
pub(super) fn inclusive_mut(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/ole32/guidtext.rs", |text| {
        text.replacen("    for (slot, unit) in units.iter_mut().skip(1).zip(text) {", "    units.get_mut(1..=PLAIN_LEN)?.copy_from_slice(text);\n    for (slot, unit) in units.iter_mut().skip(1).zip(text) {", 1)
    });
}

const SLICED_VARIANT: &str = "
fn sample(flags: u32) -> u32 {
    match attempts(flags, None) {
        [(_, Attempt::Base64(requested))] => chosen(*requested),
        _ => 0,
    }
}
";

pub(super) fn sliced_variant(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/crypt32/decode.rs", SLICED_VARIANT);
}

const PIECES: &str = "
fn sample(pieces: &[Piece], late: bool) -> u32 {
    match (pieces, late) {
        ([Piece::Year(year), Piece::Number(month) | Piece::Month(month)], _) => year.wrapping_add(*month),
        _ => 0,
    }
}
";

/// 自己試験: 日付の部分の並びを、列挙子の型紙の切れ端で分ける。
pub(super) fn sliced_pieces(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/oleaut32/variant/change/date/shape.rs", PIECES);
}

const PARTS: &str = "
fn sample(parts: [Option<u32>; 3]) -> u32 {
    match parts {
        [Some(year), Some(month), day] => year.wrapping_add(month).wrapping_add(day.unwrap_or(1)),
        _ => 0,
    }
}
";

/// 自己試験: 配列に並べた日付の部分を、Some の型紙の並びで分ける。
pub(super) fn sliced_options(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/oleaut32/variant/change/date/shape.rs", PARTS);
}

#[cfg(test)]
mod tests {
    use super::{PARTS, PIECES, SLICED_VARIANT, check};
    use crate::Report;

    #[test]
    fn a_variant_is_found_only_inside_a_slice_pattern() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(SLICED_VARIANT), 1);
        assert_eq!(count(&SLICED_VARIANT.replace("Attempt::Base64(requested)", "requested")), 0);
        assert_eq!(count(PIECES), 1);
        assert_eq!(count(PARTS), 1);
        assert_eq!(count(&PARTS.replace("[Some(year), Some(month), day]", "[year, month, day]")), 0);
        assert_eq!(count(&PIECES.replace("Piece::Year(year), Piece::Number(month) | Piece::Month(month)", "year, month")), 0);
        assert_eq!(count(&PIECES.replace("[Piece::Year(year), Piece::Number(month) | Piece::Month(month)]", "(Piece::Year(year), Piece::Month(month))")), 0);
    }
}
