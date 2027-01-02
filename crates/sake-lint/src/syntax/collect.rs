//! 道筋、マクロ、大域の状態、呼び出しを集める。

use std::collections::{BTreeMap, BTreeSet};

use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;

use super::names::{TypePaths, interior_path, path_text, resolve};
use super::shapes::{Deciding, blind, calculates, computes, flag_test, leaves, macro_entry, passes, primitives, refines};
use super::{Facts, Fallback, Global};

/// 二つ目の集め: 道筋、マクロ、大域の状態、呼び出し。
pub(super) struct Collect<'a> {
    pub(super) aliases: &'a BTreeMap<String, String>,
    pub(super) interior: &'a BTreeSet<String>,
    /// `#[cfg(test)]` の mod の中か。
    pub(super) testing: bool,
    /// 関数の本体の中か (定数の初めの値は、組む時に決まるので外)。
    pub(super) body: bool,
    pub(super) facts: Facts,
}

impl Collect<'_> {
    /// 中身 (`found` の腕) をそのまま返し、無ければ `other` にする `match` か `if let` を、理由の無い代わりの値として数える。
    fn choice(&mut self, line: usize, found: (&syn::Pat, &syn::Expr), other: &syn::Expr) {
        if !self.testing && passes(found.0, found.1) && !leaves(other) {
            self.facts.fallbacks.push((line, Fallback::Unexplained("Some(x) => x".to_owned())));
        }
    }
}

impl Collect<'_> {
    /// 公開の関数 `sig` の本体 `body` が分岐か計算をし、答えが Flux の篩型 (`attributes`) で証明されていないなら覚える。
    fn decides(&mut self, (attributes, vis): (&[syn::Attribute], &syn::Visibility), sig: &syn::Signature, body: &syn::Block) {
        let mut deciding = Deciding(false);
        deciding.visit_block(body);
        if deciding.0 && !self.testing && !attributes.iter().any(|attribute| refines(attribute) || macro_entry(attribute)) && matches!(vis, syn::Visibility::Public(_)) {
            self.facts.deciding.push((sig.ident.span().start().line, sig.ident.to_string()));
        }
    }

    /// `body` を、関数の本体の中 (`inside`) か外かとして見る。
    fn within(&mut self, inside: bool, body: impl FnOnce(&mut Self)) {
        let outer = core::mem::replace(&mut self.body, inside);
        body(self);
        self.body = outer;
    }

    /// 関数の本体の中の計算なら覚える。
    fn calculation(&mut self, line: usize) {
        if self.body && !self.testing {
            self.facts.calculations.push(line);
        }
    }

    /// 公開の関数か公開の trait の関数 `sig` が、同じ基本の型の引数を二つ以上取るなら覚える。`extern "C"` の関数を呼ぶのは他の言語で、Rust の型は呼ぶ側に
    /// 届かないので見ない。
    fn signature(&mut self, vis: &syn::Visibility, sig: &syn::Signature) {
        if self.testing || sig.abi.is_some() || !matches!(vis, syn::Visibility::Public(_)) {
            return;
        }
        let mut found = Vec::new();
        for input in &sig.inputs {
            if let syn::FnArg::Typed(typed) = input {
                primitives(&typed.pat, &typed.ty, &mut found);
            }
        }
        found.sort_unstable();
        if found.windows(2).any(|pair| matches!(pair, [first, second] if first == second)) {
            self.facts.swappable.push((sig.ident.span().start().line, sig.ident.to_string()));
        }
    }
}

impl<'ast> Visit<'ast> for Collect<'_> {
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let outer = self.testing;
        self.testing |= node.attrs.iter().any(|attribute| attribute.meta.require_list().is_ok_and(|list| list.path.is_ident("cfg") && list.tokens.to_string() == "test"));
        syn::visit::visit_item_mod(self, node);
        self.testing = outer;
    }

    fn visit_expr_match(&mut self, node: &'ast syn::ExprMatch) {
        if let [first, second] = node.arms.as_slice()
            && first.guard.is_none()
            && second.guard.is_none()
        {
            for (found, other) in [(first, second), (second, first)] {
                if blind(&other.pat) {
                    self.choice(node.match_token.span().start().line, (&found.pat, &found.body), &other.body);
                }
            }
        }
        syn::visit::visit_expr_match(self, node);
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        if let (syn::Expr::Let(choice), [syn::Stmt::Expr(found, None)], Some((_, other))) = (&*node.cond, node.then_branch.stmts.as_slice(), &node.else_branch) {
            self.choice(node.if_token.span().start().line, (&choice.pat, found), other);
        }
        syn::visit::visit_expr_if(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.signature(&node.vis, &node.sig);
        self.decides((&node.attrs, &node.vis), &node.sig, &node.block);
        self.within(true, |inner| syn::visit::visit_item_fn(inner, node));
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.signature(&node.vis, &node.sig);
        self.decides((&node.attrs, &node.vis), &node.sig, &node.block);
        self.within(true, |inner| syn::visit::visit_impl_item_fn(inner, node));
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        for item in &node.items {
            if let syn::TraitItem::Fn(method) = item {
                self.signature(&node.vis, &method.sig);
            }
        }
        syn::visit::visit_item_trait(self, node);
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.within(true, |inner| syn::visit::visit_trait_item_fn(inner, node));
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        self.within(false, |inner| syn::visit::visit_item_const(inner, node));
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        if computes(&node.op) {
            self.calculation(node.span().start().line);
        }
        if matches!(node.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) {
            for side in [&node.left, &node.right] {
                if let Some(flag) = flag_test(side) {
                    self.visit_expr(&flag.left);
                    self.visit_expr(&flag.right);
                } else {
                    self.visit_expr(side);
                }
            }
        } else {
            syn::visit::visit_expr_binary(self, node);
        }
    }

    fn visit_item_use(&mut self, _: &'ast syn::ItemUse) {}

    fn visit_path(&mut self, node: &'ast syn::Path) {
        self.facts.paths.push((node.span().start().line, resolve(self.aliases, &path_text(node))));
        syn::visit::visit_path(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        let mut paths = TypePaths::default();
        paths.visit_type(&node.ty);
        let interior = paths.found.iter().any(|path| interior_path(&resolve(self.aliases, path), self.interior));
        if matches!(node.mutability, syn::StaticMutability::Mut(_)) || interior {
            self.facts.globals.push((node.span().start().line, Global::Process));
        }
        self.within(false, |inner| syn::visit::visit_item_static(inner, node));
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let line = node.span().start().line;
        let name = resolve(self.aliases, &path_text(&node.path));
        if name.rsplit("::").next() == Some("thread_local") {
            self.facts.globals.push((line, Global::Thread));
        }
        self.facts.macros.push((line, name));
        // 中身は式の並び (`println!("{}", x)`・`vec![a, b]`・`vec![a; n]`) として読めれば、その式も見る。
        let comma = node.parse_body_with(Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated).map(|exprs| exprs.into_iter().collect::<Vec<_>>());
        let exprs = comma.or_else(|_| node.parse_body_with(Punctuated::<syn::Expr, syn::Token![;]>::parse_terminated).map(|exprs| exprs.into_iter().collect()));
        if let Ok(exprs) = exprs {
            for expr in &exprs { self.visit_expr(expr); }
        }
        syn::visit::visit_macro(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.facts.foreign.push(node.span().start().line);
        syn::visit::visit_item_foreign_mod(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        if calculates(node) {
            self.calculation(node.method.span().start().line);
        }
        self.facts.methods.push((node.method.span().start().line, node.method.to_string()));
        syn::visit::visit_expr_method_call(self, node);
    }
}
