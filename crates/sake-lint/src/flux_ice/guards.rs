//! Flux が match の合流で止まった形 (判定は一つの match か if の中で完結する) と、可変の借りを返す関数ポインターの引数。

use syn::visit::Visit;
use syn::{Arm, BinOp, Expr, ExprIf, ExprMatch, FnArg, Ident, Pat, Path, ReturnType, Signature, Stmt, Type};

use crate::Report;

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    // 条件付きの腕も、self の欄を写して比べる if も、Option を可変で借りて返す型もない大半のファイルでは構文木をたどらない。
    if !text.contains(" = self.") && !text.split([')', '}']).skip(1).any(|tail| tail.trim_start().starts_with("if ")) && !text.lines().any(|line| line.contains(" if ") && line.contains(" => ")) && !text.contains("-> &mut Option<") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Guards { path, report }.visit_file(&file);
    }
}

struct Guards<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Guards<'_> {
    fn visit_signature(&mut self, node: &'ast Signature) {
        for input in &node.inputs {
            if let FnArg::Typed(input) = input
                && borrowed_option(&input.ty)
            {
                self.report.add(self.path, node.fn_token.span.start().line, "Option を可変で借りて返す関数ポインターを引数に取ると、分けても書いても Flux が止まる (どの欄かを列挙で渡し、読むのと書くのをメソッドにする)");
            }
        }
        syn::visit::visit_signature(self, node);
    }

    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        let line = node.match_token.span.start().line;
        if sibling_guard(node) {
            self.report.add(self.path, line, "同じ値の欄を Some の条件とメソッドの受け手に使うと Flux が合流で止まる (条件を先に判定し let Some で取り出す)");
        }
        if repeated_guard(node) {
            self.report.add(self.path, line, "複数の列挙子を同じ条件の有無で二度ずつ分けると Flux が合流で止まる (各腕の中で if を使う)");
        }
        if repeated_braced_guard(node) {
            self.report.add(self.path, line, "欄の名前で分ける列挙子 (`E::V { .. }`) を条件付きの腕と、他の列挙子と `|` でまとめた条件なしの腕で二度分けると Flux が合流で止まる (一度だけ分けて腕の中で if を使う)");
        }
        if guarded_beside_literals(node) {
            self.report.add(self.path, line, "欄の値を比べる型紙 (`E::V { a: true, b: false }`) と条件付きの腕を一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。欄を名前で受けて腕の中で if を使う)");
        }
        if parted_then_guarded_none(node) {
            self.report.add(self.path, line, "Some(列挙::列挙子(..))・Some(型 { .. })・Some((..))・Some(0) で中身を分ける腕と、条件付きの None の腕を一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。None の条件を match の前に判定する)");
        }
        if guarded_literal_some(node) {
            self.report.add(self.path, line, "組の中の Some を値と比べる型紙を、他の型紙と `|` でまとめて条件を付けると Flux が止まる (place_ty.rs の index out of bounds。条件を match の前に判定する)");
        }
        if held_then_guarded_none(node) && !parted_then_guarded_none(node) {
            self.report.add(self.path, line, "Some(列挙::列挙子)・Some(定数) で分ける腕と、条件付きの None の腕を (組なら同じ所に) 一つの match に並べると Flux が止まる (place_ty.rs の index out of bounds。None を let else で先に分けるか、条件を真偽値にして組に加える)");
        }
        if guarded_beside_whole(node) {
            self.report.add(self.path, line, "欄の Option の match で、中身の欄を条件にした Some の腕と、残りをまとめた条件なしの腕 (`Some(_) | None`) を並べると Flux が合流で止まる (E0999。Option::filter で条件を先に当て、Some と None だけに分ける)");
        }
        if guarded_wild(node) {
            self.report.add(self.path, line, "何にも合う条件付きの腕 (`_ if ..`) と条件付きの Some の腕 (組の中の Some も) を一つの match に並べると Flux が合流で止まる (type_env.rs の内部エラー。条件を match の前の if で判定する)");
        }
        syn::visit::visit_expr_match(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast ExprIf) {
        if chained_self_field(node) {
            self.report.add(self.path, node.if_token.span.start().line, "self の欄を写す if let に && で条件を続け、中で self のメソッドを呼ぶと Flux が合流で止まる (E0999。欄を先に let で写し、真偽値を作ってから if で分ける)");
        }
        syn::visit::visit_expr_if(self, node);
    }
}

// match length { _ if !existed => .., Some(length) if how == ALWAYS => .., Some(length) => .., None => {} }
// (CreateFileA の変更の知らせ、kernel32/open.rs)
// match (axis, place) { (Some(axis), place) if kind == ANY_AXIS => .., _ if !optional => .., (None, Place::Whole) => .., .. }
// (軸を一つだけ読む形式、dinput8/mouse.rs。PR #229 の flux の失敗)
fn guarded_wild(node: &ExprMatch) -> bool {
    let guarded = |arm: &&Arm| arm.guard.is_some();
    node.arms.iter().filter(guarded).any(|arm| matches!(arm.pat, Pat::Wild(_)))
        && node.arms.iter().filter(guarded).any(|arm| parts_some(&arm.pat))
}

// match (mark, requested) { (Some(b'-' | b'_'), _) | (None, Alphabet::Url) if !strict => .., .. }
// (Base64 の字の選び方、crypt32/decode.rs)
fn guarded_literal_some(node: &ExprMatch) -> bool {
    node.arms.iter().filter(|arm| arm.guard.is_some()).any(|arm| {
        let Pat::Or(or) = &arm.pat else { return false };
        or.cases.iter().any(|case| {
            let Pat::Tuple(tuple) = case else { return false };
            tuple.elems.iter().any(|elem| matches!(elem, Pat::TupleStruct(some) if some.path.is_ident("Some") && some.elems.iter().any(literal)))
        })
    })
}

/// 値と比べる型紙か (`|` でまとめたものも)。
fn literal(pat: &Pat) -> bool {
    if let Pat::Or(or) = pat {
        return or.cases.iter().any(literal);
    }
    matches!(pat, Pat::Lit(_))
}

// 欄を写した Option を、その中身の欄の真偽で分ける: match job.asked { Some(asked) if !asked.wide => .., Some(_) | None => .. }
// (mmio の手続きに渡す名前、winmm/mmio/run.rs。PR #244 の flux の失敗)
fn guarded_beside_whole(node: &ExprMatch) -> bool {
    if !matches!(&*node.expr, Expr::Field(_)) {
        return false;
    }
    let whole = |arm: &Arm| {
        let Pat::Or(cases) = &arm.pat else { return false };
        arm.guard.is_none() && cases.cases.iter().any(parts_some)
    };
    let own_field = |arm: &Arm| {
        let (Some((_, condition)), Pat::TupleStruct(pat)) = (&arm.guard, &arm.pat) else { return false };
        let condition = if let Expr::Unary(not) = &**condition { &not.expr } else { condition };
        let (Expr::Field(field), Some(Pat::Ident(bound))) = (&**condition, pat.elems.first()) else { return false };
        parts_some(&arm.pat) && name(&field.base) == Some(&bound.ident)
    };
    node.arms.iter().any(own_field) && node.arms.iter().any(whole)
}

/// 型紙が Some を分けるか (組の要素の中の Some も)。
fn parts_some(pat: &Pat) -> bool {
    if let Pat::Tuple(tuple) = pat {
        return tuple.elems.iter().any(parts_some);
    }
    matches!(pat, Pat::TupleStruct(pat) if pat.path.is_ident("Some"))
}

// if let Some(coming) = self.coming && coming.0 == hwnd.0 { self.replace(..); }
// (前面へ来る途中のウィンドウの取り消し、user32/input/activation.rs)
fn chained_self_field(node: &ExprIf) -> bool {
    let Expr::Binary(chain) = &*node.cond else { return false };
    let (BinOp::And(_), Expr::Let(bound)) = (&chain.op, &*chain.left) else { return false };
    let Expr::Field(field) = &*bound.expr else { return false };
    let on_self = |expr: &Expr| name(expr).is_some_and(|ident| ident == "self");
    on_self(&field.base)
        && node.then_branch.stmts.iter().any(|stmt| match stmt {
            Stmt::Expr(Expr::MethodCall(call), _) => on_self(&call.receiver),
            Stmt::Expr(..) | Stmt::Local(_) | Stmt::Item(_) | Stmt::Macro(_) => false,
        })
}

// fn handed(ctx, kept: fn(&mut Handed) -> &mut Option<Handle>, ..) { let kept = kept(&mut user.station); .. *kept = Some(handle); }
// (GetThreadDesktop と GetProcessWindowStation の覚えたハンドル、user32/station.rs。PR #193 の flux の失敗)
fn borrowed_option(ty: &Type) -> bool {
    let Type::BareFn(pointer) = ty else { return false };
    let ReturnType::Type(_, given) = &pointer.output else { return false };
    let Type::Reference(given) = &**given else { return false };
    let Type::Path(inner) = &*given.elem else { return false };
    given.mutability.is_some() && inner.path.segments.last().is_some_and(|segment| segment.ident == "Option")
}

// match handles.get(h) { Some(Object::Section(key, rights)) => .., None if h == 0 => .., .. }
// (MapViewOfFile の写像のハンドル、mapping.rs。PR #170 の flux の失敗)
// match dcs.get(dc) { Some(WindowDc { hwnd, kind: DcKind::Get }) if .. => .., None if released => .., .. }
// match given { Some((true, DcKind::Own)) => .., None if released => .., .. }
// (ReleaseDC・EndPaint の DC、user32/paint.rs)
// match table.get(at).copied() { None if named => .., Some(0) => .., .. } (シェーダーの宣言、d3d9/code/pixel.rs)
fn parted_then_guarded_none(node: &ExprMatch) -> bool {
    let parts = node.arms.iter().any(|arm| {
        let Pat::TupleStruct(pat) = &arm.pat else { return false };
        pat.path.is_ident("Some")
            && match pat.elems.first() {
                Some(Pat::TupleStruct(inner)) => inner.path.segments.len() == 2 && !inner.elems.is_empty(),
                Some(Pat::Struct(inner)) => !inner.fields.is_empty(),
                Some(Pat::Tuple(inner)) => !inner.elems.is_empty(),
                Some(Pat::Lit(_) | Pat::Range(_)) => true,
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

/// 変数の名前だけの式なら、その名前。
pub(super) fn name(expr: &Expr) -> Option<&Ident> {
    let Expr::Path(path) = expr else { return None };
    path.path.get_ident()
}

// match b.playing { Some(p) if b.active => b.advance(p)..., ... }
fn sibling_guard(node: &ExprMatch) -> bool {
    let Expr::Field(source) = &*node.expr else { return false };
    let Some(owner) = name(&source.base) else { return false };
    node.arms.iter().any(|arm| {
        let Some((_, condition)) = &arm.guard else { return false };
        let Expr::Field(field) = &**condition else { return false };
        let Pat::TupleStruct(pat) = &arm.pat else { return false };
        if name(&field.base) != Some(owner) || !pat.path.is_ident("Some") || !matches!(pat.elems.first(), Some(Pat::Ident(_))) {
            return false;
        }
        let mut receiver = &*arm.body;
        while let Expr::MethodCall(call) = receiver {
            if name(&call.receiver) == Some(owner) {
                return true;
            }
            receiver = &call.receiver;
        }
        false
    })
}

fn variant(arm: &Arm) -> Option<(&Ident, &Ident)> {
    let Pat::TupleStruct(pat) = &arm.pat else { return None };
    let mut path = pat.path.segments.iter();
    let pair = (&path.next()?.ident, &path.next()?.ident);
    path.next().is_none().then_some(pair)
}

// 判定対象は同じ enum で、条件なしの腕もある異なる二種類以上の列挙子。
fn repeated_guard(node: &ExprMatch) -> bool {
    let mut seen = Vec::new();
    let mut arms = node.arms.iter();
    while let Some(arm) = arms.next() {
        let Some((_, cond)) = &arm.guard else { continue };
        let (Some(flag), Some((kind, tag))) = (name(cond), variant(arm)) else { continue };
        if !arms.as_slice().iter().any(|other| other.guard.is_none() && variant(other) == Some((kind, tag))) {
            continue;
        }
        if seen.iter().any(|&(f, k, t)| f == flag && k == kind && t != tag) {
            return true;
        }
        seen.push((flag, kind, tag));
    }
    false
}

/// 腕の型紙の中の、欄の名前で分ける列挙子 (`E::V { .. }`) の道 (組と `|` の中も)。
fn braced(pat: &Pat, found: &mut Vec<String>) {
    match pat {
        Pat::Struct(pat) => found.push(path_text(&pat.path)),
        Pat::Or(or) => or.cases.iter().for_each(|case| braced(case, found)),
        Pat::Tuple(tuple) => tuple.elems.iter().for_each(|elem| braced(elem, found)),
        Pat::Paren(paren) => braced(&paren.pat, found),
        Pat::Reference(reference) => braced(&reference.pat, found),
        Pat::Ident(ident) => {
            if let Some((_, sub)) = &ident.subpat {
                braced(sub, found);
            }
        }
        // 欄の名前で分けない型紙 (syn の Pat は列挙子が増えうるので、残りも何もしない)。
        Pat::Const(_) | Pat::Lit(_) | Pat::Macro(_) | Pat::Path(_) | Pat::Range(_) | Pat::Rest(_) | Pat::Slice(_) | Pat::TupleStruct(_) | Pat::Type(_) | Pat::Verbatim(_) | Pat::Wild(_) | _ => {}
    }
}

pub(super) fn path_text(path: &Path) -> String {
    path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::")
}

// Effect::XmmLoad { xmm, lane } if lane == want => .., Effect::XmmLoad { .. } => ..
// (Kind::Key { .. } | Kind::Mouse { .. }, true) if !hit.sets_cursor() => .., (Kind::Key { .. } | Kind::Mouse { .. }, true) => ..
fn repeated_braced_guard(node: &ExprMatch) -> bool {
    let mut arms = node.arms.iter();
    while let Some(arm) = arms.next() {
        if arm.guard.is_none() {
            continue;
        }
        let mut guarded = Vec::new();
        braced(&arm.pat, &mut guarded);
        let repeated = arms.as_slice().iter().filter(|other| other.guard.is_none()).any(|other| {
            let mut plain = Vec::new();
            braced(&other.pat, &mut plain);
            plain.sort();
            plain.dedup();
            // 合流で止まるのは、欄の型の違う複数の列挙子を `|` でまとめた腕 (一つの列挙子だけなら Flux は通す)。
            plain.len() > 1 && guarded.iter().any(|path| plain.contains(path))
        });
        if repeated {
            return true;
        }
    }
    false
}

// Kind::TextStatic if plain => .., Kind::Edit { in_combo: true, multiline: false } => ..
// 条件の腕があると、欄の値を比べる型紙の欄も借りられ、place_ty.rs の index out of bounds で止まる (コントロールの色の問い、
// user32/control/repaint.rs)。
fn guarded_beside_literals(node: &ExprMatch) -> bool {
    node.arms.iter().any(|arm| arm.guard.is_some()) && node.arms.iter().any(|arm| compares_fields(&arm.pat))
}

/// 欄の名前で分ける型紙の欄を二つ以上、値と比べるか。
fn compares_fields(pat: &Pat) -> bool {
    match pat {
        Pat::Struct(pat) => pat.fields.iter().filter(|field| matches!(&*field.pat, Pat::Lit(_))).count() > 1,
        Pat::Or(or) => or.cases.iter().any(compares_fields),
        Pat::Const(_) | Pat::Ident(_) | Pat::Lit(_) | Pat::Macro(_) | Pat::Paren(_) | Pat::Path(_) | Pat::Range(_) | Pat::Reference(_) | Pat::Rest(_) | Pat::Slice(_) | Pat::Tuple(_) | Pat::TupleStruct(_) | Pat::Type(_) | Pat::Verbatim(_) | Pat::Wild(_) | _ => false,
    }
}

const LITERALS: &str = "
const fn sample(kind: &Kind, plain: bool) -> u32 {
    match kind {
        Kind::TextStatic if plain => 1,
        Kind::Edit { in_combo: true, multiline: false } => 2,
        Kind::TextStatic | Kind::Edit { .. } => 3,
    }
}
";

const BRACED: &str = "
fn sample(effect: Effect, lane: u8) -> Option<u8> {
    match effect {
        Effect::XmmLoad { xmm, lane: read } if read == lane => Some(xmm),
        Effect::XmmLoad { .. } | Effect::Store { .. } => None,
    }
}
";

const FIELD: &str = "
fn sample(b: &Buffer) -> u64 {
    match b.playing {
        Some(play)
            if b.active => b.advance(play).saturating_sub(1),
        _ => 0,
    }
}
";

const VARIANTS: &str = "
fn sample(brush: Brush, mono: bool) {
    match brush {
        Brush::Solid(c) if mono => checker(c),
        Brush::Solid(c) => solid(c),
        Brush::Dib(..) if mono => reject(),
        Brush::Dib(colors) => pattern(colors),
    }
}
";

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

const GUARDED_NONE_TUPLE: &str = "
fn sample(given: Option<(bool, DcKind)>, released: bool) -> u32 {
    match given {
        Some((true, DcKind::Own)) => 1,
        None if released => 0,
        Some(_) | None => 2,
    }
}
";

const BORROWED_OPTION: &str = "
fn sample(handed: &mut Handed, kept: fn(&mut Handed) -> &mut Option<Handle>, made: Handle) -> Handle {
    let kept = kept(handed);
    if let Some(handle) = *kept {
        return handle;
    }
    *kept = Some(made);
    made
}
";

pub(super) fn borrowed_option_pointer(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/station.rs", BORROWED_OPTION);
}

const GUARDED_WILD: &str = "
fn sample(length: Option<u64>, existed: bool, always: bool) -> u32 {
    match length {
        _ if !existed => 1,
        Some(length) if always => emptied(length),
        Some(_) => 2,
        None => 3,
    }
}
";

const CHAINED_FIELD: &str = "
impl Sample {
    fn withdraw(&mut self, hwnd: Hwnd) {
        if let Some(coming) = self.coming && coming.0 == hwnd.0 {
            self.replace(self.focused, None);
        }
    }
}
";

const GUARDED_LITERAL: &str = "
fn sample(mark: Option<u8>, requested: Alphabet, strict: bool) -> u32 {
    match (mark, requested) {
        (Some(b'-' | b'_'), _) | (None, Alphabet::Url) if !strict => 1,
        (_, Alphabet::Url) => 2,
        (_, Alphabet::Standard) => 3,
    }
}
";

pub(super) fn guarded_literal(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/crypt32/decode.rs", GUARDED_LITERAL);
}

/// 自己試験: 手続きに渡す名前を、条件付きの Some の腕と残りをまとめた腕で分ける (PR #244 の flux の失敗)。
pub(super) fn guarded_beside_whole_arm(repo: &mut crate::Repo) {
    repo.edit("crates/sake/src/win/winmm/mmio/run.rs", |text| format!("{text}\nfn broken(job: &Job) -> u32 {{\n    match job.asked {{\n        Some(asked) {} !asked.wide => asked.name,\n        Some(_) | None => 0,\n    }}\n}}\n", "if"));
}

pub(super) fn guarded_wild_arm(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/kernel32/open.rs", GUARDED_WILD);
}

const GUARDED_WILD_TUPLE: &str = "
fn broken_guarded_wild_tuple(axis: Option<u8>, late: bool, optional: bool) -> u8 {
    match (axis, late) {
        (Some(axis), _) if axis > 1 => axis,
        _ if !optional => 0,
        (None, false) => 1,
        (Some(_) | None, _) => 2,
    }
}
";

pub(super) fn guarded_wild_tuple(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/dinput8/mouse.rs", GUARDED_WILD_TUPLE);
}

pub(super) fn chained_field(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/input/activation.rs", CHAINED_FIELD);
}

pub(super) fn guarded_none_fields(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/paint.rs", GUARDED_NONE_FIELDS);
}

pub(super) fn guarded_none_literal(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/code/pixel.rs", GUARDED_NONE_LITERAL);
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

pub(super) fn field(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/dsound/notify.rs", FIELD);
}

pub(super) fn variants(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/gdi32/draw/mod.rs", VARIANTS);
}

pub(super) fn literal_fields(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/user32/control/repaint.rs", LITERALS);
}

pub(super) fn braced_variants(repo: &mut crate::Repo) {
    repo.append("crates/sake-wasm/src/tier/xmm.rs", BRACED);
}

#[cfg(test)]
mod tests {
    use super::{BORROWED_OPTION, BRACED, CHAINED_FIELD, FIELD, GUARDED_LITERAL, GUARDED_NONE, GUARDED_NONE_CONSTANT, GUARDED_NONE_FIELDS, GUARDED_NONE_LITERAL, GUARDED_NONE_TUPLE, GUARDED_WILD, LITERALS, VARIANTS, check};
    use crate::Report;

    #[test]
    fn guards_are_local_to_one_match_and_receiver() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(FIELD), 1);
        assert_eq!(count(GUARDED_NONE), 1);
        assert_eq!(count(&GUARDED_NONE.replace("None if handle == 0 => 6,", "")), 0);
        assert_eq!(count(&GUARDED_NONE.replace("Some(Object::Section(key, rights)) => key.0 + rights.0,", "Some(found) => found.0,")), 0);
        assert_eq!(count(GUARDED_NONE_FIELDS), 1);
        assert_eq!(count(&GUARDED_NONE_FIELDS.replace("None if released => 0,", "")), 0);
        assert_eq!(count(GUARDED_NONE_LITERAL), 1);
        assert_eq!(count(&GUARDED_NONE_LITERAL.replace("None if named => 1,", "")), 0);
        assert_eq!(count(&GUARDED_NONE_LITERAL.replace("Some(0) => 2,", "")), 0);
        assert_eq!(count(GUARDED_NONE_TUPLE), 1);
        assert_eq!(count(&GUARDED_NONE_TUPLE.replace("Some((true, DcKind::Own))", "Some(given)")), 0);
        assert_eq!(count(GUARDED_NONE_CONSTANT), 1);
        assert_eq!(count(&GUARDED_NONE_CONSTANT.replace("ERROR", "error")), 0);
        assert_eq!(count(&GUARDED_NONE_CONSTANT.replace(" if cut", "")), 0);
        assert_eq!(count(BORROWED_OPTION), 1);
        assert_eq!(count(&BORROWED_OPTION.replace("&mut Option<Handle>", "&Option<Handle>")), 0);
        assert_eq!(count("fn ok(handed: &mut Handed) -> &mut Option<Handle> { &mut handed.desktop }"), 0);
        assert_eq!(count(VARIANTS), 1);
        assert_eq!(count(GUARDED_LITERAL), 1);
        assert_eq!(count(&GUARDED_LITERAL.replace(" if !strict", "")), 0);
        assert_eq!(count(&GUARDED_LITERAL.replace("b'-' | b'_'", "mark")), 0);
        assert_eq!(count(&FIELD.replace("b.active", "other.active")), 0);
        assert_eq!(count(&FIELD.replace("b.advance", "other.advance")), 0);
        assert_eq!(count(&VARIANTS.replace("Dib(..) if mono", "Dib(..) if flag")), 0);
        assert_eq!(count(&VARIANTS.replace("Brush::Dib", "Other::Dib")), 0);
        assert_eq!(count("fn ok() { match b { B::A(..) if mono => (), B::A(x) => a(x) } match b { B::B(..) if mono => (), B::B(x) => b(x) } }"), 0);
        assert_eq!(count("fn ok() { match b { B::A(x) => if mono { a(x) }, B::B(y) => if mono { b(y) } } }"), 0);
        assert_eq!(count("fn ok() { /* match b.x { Some(x) if b.y => b.f(x), _ => 0 } */ }"), 0);
        assert_eq!(count(LITERALS), 1);
        assert_eq!(count(&LITERALS.replace(" if plain", "")), 0);
        assert_eq!(count(&LITERALS.replace("in_combo: true, multiline: false", "..")), 0);
        assert_eq!(count(GUARDED_WILD), 1);
        assert_eq!(count(&GUARDED_WILD.replace("_ if !existed => 1,", "")), 0);
        assert_eq!(count(&GUARDED_WILD.replace("Some(length) if always => emptied(length),", "")), 0);
        assert_eq!(count(CHAINED_FIELD), 1);
        assert_eq!(count(&CHAINED_FIELD.replace(" && coming.0 == hwnd.0", "")), 0);
        assert_eq!(count(&CHAINED_FIELD.replace("= self.coming", "= coming")), 0);
        assert_eq!(count(&CHAINED_FIELD.replace("self.replace(self.focused, None)", "replace(coming)")), 0);
        assert_eq!(count(BRACED), 1);
        assert_eq!(count(&BRACED.replace("Effect::XmmLoad { .. } | ", "")), 0);
        assert_eq!(count("fn bad() { match (k, r) { (K::A { .. } | K::B { .. }, true) if f() => 1, (K::A { .. } | K::B { .. }, true) => 2 } }"), 1);
        assert_eq!(count("fn ok() { match e { E::A { x } => if x { 1 } else { 2 }, E::B { .. } => 3 } }"), 0);
        assert_eq!(count("fn ok() { match e { E::A { x } if x => 1, E::A { .. } | E::B => 2 } }"), 0);
        assert_eq!(count("fn ok() { match e { E::A { x: 0 } => 1, E::A { x } if f(x) => 2, E::A { x } => 3 } }"), 0);
    }
}
