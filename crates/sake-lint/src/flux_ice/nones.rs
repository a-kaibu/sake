//! 条件付きの `None` の腕を、`Some` の中身を分ける腕と一つの match に並べる形。place_ty.rs の「index out of bounds」で止まる。

use syn::visit::Visit;
use syn::{Arm, ExprMatch, Ident, Pat};

use crate::Report;

const PARTED: &str = "Some(列挙::列挙子(..))・Some(型 { .. })・Some((..))・Some(&x)・Some(0) で中身を分ける腕と、条件付きの None の腕を一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。None の条件を match の前に判定する)";
const HELD: &str = "Some(列挙::列挙子)・Some(定数) で分ける腕と、条件付きの None の腕を (組なら同じ所に) 一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。None を let else で先に分けるか、条件を真偽値にして組に加える)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("Some(") || !text.contains("None") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Nones { path, report }.visit_file(&file);
    }
}

struct Nones<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Nones<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        let line = node.match_token.span.start().line;
        if parted_then_guarded_none(node) {
            self.report.add(self.path, line, PARTED);
        } else if held_then_guarded_none(node) {
            self.report.add(self.path, line, HELD);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

// match handles.get(h) { Some(Object::Section(key, rights)) => .., None if h == 0 => .., .. }
// (MapViewOfFile の写像のハンドル、mapping.rs。PR #170 の flux の失敗)
// match dcs.get(dc) { Some(WindowDc { hwnd, kind: DcKind::Get }) if .. => .., None if released => .., .. }
// match given { Some((true, DcKind::Own)) => .., None if released => .., .. }
// (ReleaseDC・EndPaint の DC、user32/paint.rs)
// match data.get(at) { Some(&byte) => .., None if first => .., None => .. } (GIF の塊の印、sake-image/src/file/gif.rs)
// match table.get(at).copied() { None if named => .., Some(0) => .., .. } (シェーダーの宣言、d3d9/code/pixel.rs)
fn parted_then_guarded_none(node: &ExprMatch) -> bool {
    let parts = node.arms.iter().any(|arm| {
        let Pat::TupleStruct(pat) = &arm.pat else { return false };
        pat.path.is_ident("Some")
            && match pat.elems.first() {
                Some(Pat::TupleStruct(inner)) => inner.path.segments.len() == 2 && !inner.elems.is_empty(),
                Some(Pat::Struct(inner)) => !inner.fields.is_empty(),
                Some(Pat::Tuple(inner)) => !inner.elems.is_empty(),
                Some(Pat::Reference(_) | Pat::Lit(_) | Pat::Range(_)) => true,
                Some(Pat::Ident(inner)) => constant(&inner.ident),
                _ => false,
            }
    });
    let guarded_none = node.arms.iter().any(|arm| arm.guard.is_some() && matches!(&arm.pat, Pat::Ident(ident) if ident.ident == "None" && ident.subpat.is_none()));
    parts && guarded_none
}

// match (message, hold) { (WM_LBUTTONUP, Some(Hold::Mouse)) => .., (WM_KEYDOWN, None) if wparam == VK_SPACE => .., .. }
// (ボタンの入力の列、user32/control/button.rs。PR #222 で手元の Flux が止まった)
// match (outside, offset) { (None, None) if cut => .., (Some(ERROR), _) => .., .. } (write の行き先、sake-mac/src/calls.rs)
// match held(kind) { None if quiet => .., Some(Held::Plain) => .., Some(Held::Array) if .. => .., .. }
// (VARIANT を空にする手順、oleaut32/variant.rs。PR #269 で手元の Flux が止まった)
fn held_then_guarded_none(node: &ExprMatch) -> bool {
    if node.arms.iter().any(|arm| some_variant(&arm.pat)) && node.arms.iter().any(|arm| arm.guard.is_some() && none(&arm.pat)) {
        return true;
    }
    let places = |arm: &Arm, wanted: fn(&Pat) -> bool| -> Vec<usize> {
        let Pat::Tuple(tuple) = &arm.pat else { return Vec::new() };
        tuple.elems.iter().enumerate().filter(|(_, elem)| wanted(elem)).map(|(place, _)| place).collect()
    };
    let held: Vec<usize> = node.arms.iter().flat_map(|arm| places(arm, some_variant)).collect();
    node.arms.iter().filter(|arm| arm.guard.is_some()).any(|arm| places(arm, none).iter().any(|place| held.contains(place)))
}

/// `Some(列挙::列挙子)` か `Some(定数)`。
fn some_variant(pat: &Pat) -> bool {
    let Pat::TupleStruct(pat) = pat else { return false };
    pat.path.is_ident("Some")
        && match pat.elems.first() {
            Some(Pat::Path(inner)) => inner.path.segments.len() == 2,
            Some(Pat::Ident(inner)) => constant(&inner.ident),
            Some(Pat::Lit(_) | Pat::Range(_)) => true,
            _ => false,
        }
}

/// 型紙の中の名前が定数か (変数の名前は小文字を持つ)。
fn constant(ident: &Ident) -> bool {
    !ident.to_string().contains(|c: char| c.is_ascii_lowercase())
}

/// `None`。
fn none(pat: &Pat) -> bool {
    matches!(pat, Pat::Ident(ident) if ident.ident == "None" && ident.subpat.is_none())
}

const GUARDED_NONE: &str = "
fn sample(handles: &Handles, handle: u32) -> u32 {
    match handles.get(handle) {
        Some(Object::Section(key, rights)) => key.0 + rights.0,
        None if handle == 0 => 6,
        Some(Object::File(_)) | None => 0,
    }
}
";

const GUARDED_NONE_LITERAL: &str = "
fn sample(found: Option<u32>, named: bool) -> u32 {
    match found {
        None if named => 1,
        Some(0) => 2,
        None => 3,
        Some(_) => 4,
    }
}
";

const GUARDED_NONE_FIELDS: &str = "
fn sample(dcs: &Dcs, dc: Hgdi, hwnd: Hwnd, released: bool) -> u32 {
    match dcs.get(dc) {
        Some(WindowDc { hwnd: owner, kind: DcKind::Get }) if owner == hwnd => 1,
        None if released => 0,
        Some(_) | None => 2,
    }
}
";

const GUARDED_NONE_REFERENCE: &str = "
fn sample(given: Option<&u8>, first: bool) -> u8 {
    match given {
        Some(&byte) => byte,
        None if first => 1,
        None => 2,
    }
}
";

const GUARDED_NONE_TUPLE: &str = "
fn sample(given: Option<(bool, DcKind)>, released: bool) -> u32 {
    match given {
        Some((true, DcKind::Own)) => 1,
        None if released => 0,
        Some(_) | None => 2,
    }
}
";

pub(super) fn guarded_none_fields(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/paint.rs", GUARDED_NONE_FIELDS);
}

pub(super) fn guarded_none_reference(repo: &mut crate::Repo) {
    repo.append("crates/sake-image/src/file/gif.rs", GUARDED_NONE_REFERENCE);
}

pub(super) fn guarded_none_literal(repo: &mut crate::Repo) {
    repo.append("crates/sake-shader/src/validate/pixel.rs", GUARDED_NONE_LITERAL);
}

const GUARDED_NONE_HELD: &str = "
fn sample(message: u32, hold: Option<Hold>, space: bool) -> bool {
    match (message, hold) {
        (1, Some(Hold::Mouse)) => true,
        (2, None) if space => true,
        _ => false,
    }
}
";

const GUARDED_NONE_CONSTANT: &str = "
fn sample(outside: Option<u32>, offset: Option<i64>, cut: bool) -> u32 {
    match (outside, offset) {
        (None, None) if cut => 1,
        (Some(ERROR), _) => 2,
        _ => 3,
    }
}
";

pub(super) fn guarded_none_constant(repo: &mut crate::Repo) {
    repo.append("crates/sake-mac/src/calls.rs", GUARDED_NONE_CONSTANT);
}

pub(super) fn guarded_none_held(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/control/button.rs", GUARDED_NONE_HELD);
}

const GUARDED_NONE_VARIANT: &str = "
fn sample(held: Option<Held>, quiet: bool) -> bool {
    match held {
        None if quiet => true,
        Some(Held::Plain) => true,
        _ => false,
    }
}
";

pub(super) fn guarded_none_variant(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/oleaut32/variant.rs", GUARDED_NONE_VARIANT);
}

pub(super) fn guarded_none_tuple(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/paint.rs", GUARDED_NONE_TUPLE);
}

pub(super) fn guarded_none(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/kernel32/mapping.rs", GUARDED_NONE);
}

#[cfg(test)]
mod tests {
    use super::{GUARDED_NONE, GUARDED_NONE_CONSTANT, GUARDED_NONE_FIELDS, GUARDED_NONE_LITERAL, GUARDED_NONE_REFERENCE, GUARDED_NONE_TUPLE, check};
    use crate::Report;

    #[test]
    fn only_a_conditional_none_beside_a_parted_some_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(GUARDED_NONE), 1);
        assert_eq!(count(&GUARDED_NONE.replace("None if handle == 0 => 6,", "")), 0);
        assert_eq!(count(&GUARDED_NONE.replace("Some(Object::Section(key, rights)) => key.0 + rights.0,", "Some(found) => found.0,")), 0);
        assert_eq!(count(GUARDED_NONE_FIELDS), 1);
        assert_eq!(count(&GUARDED_NONE_FIELDS.replace("None if released => 0,", "")), 0);
        assert_eq!(count(GUARDED_NONE_LITERAL), 1);
        assert_eq!(count(&GUARDED_NONE_LITERAL.replace("None if named => 1,", "")), 0);
        assert_eq!(count(&GUARDED_NONE_LITERAL.replace("Some(0) => 2,", "")), 0);
        for parted in ["Some(&byte) => byte", "Some(0x21) => 3", "Some(1..=9) => 3"] {
            assert_eq!(count(&GUARDED_NONE_REFERENCE.replace("Some(&byte) => byte", parted)), 1);
        }
        assert_eq!(count(&GUARDED_NONE_REFERENCE.replace("&byte", "byte")), 0);
        assert_eq!(count(&GUARDED_NONE_REFERENCE.replace("None if first => 1,", "")), 0);
        assert_eq!(count(GUARDED_NONE_TUPLE), 1);
        assert_eq!(count(&GUARDED_NONE_TUPLE.replace("Some((true, DcKind::Own))", "Some(given)")), 0);
        assert_eq!(count(GUARDED_NONE_CONSTANT), 1);
        assert_eq!(count(&GUARDED_NONE_CONSTANT.replace("ERROR", "error")), 0);
        assert_eq!(count(&GUARDED_NONE_CONSTANT.replace(" if cut", "")), 0);
    }
}
