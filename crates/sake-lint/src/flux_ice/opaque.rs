//! Flux が戻り値の注釈で止まる形: 参照を受け取って `impl Trait` を返す関数の注釈で、戻り値を `_` と書く。

use syn::visit::Visit;
use syn::{Attribute, FnArg, ImplItemFn, ItemFn, Meta, ReturnType, Signature, Type};

use crate::Report;

const WHY: &str = "参照を受け取って impl Trait を返す関数の注釈で戻り値を `_` と書くと Flux が ICE で止まる (struct_compat.rs の index out of bounds。スライスか集めた Vec を返す)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    if !text.contains("-> _)]") {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Opaque { path, report }.visit_file(&file);
    }
}

struct Opaque<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl Opaque<'_> {
    fn judge(&mut self, attrs: &[Attribute], sig: &Signature) {
        let lends = sig.inputs.iter().any(|arg| match arg {
            FnArg::Receiver(receiver) => receiver.reference.is_some(),
            FnArg::Typed(typed) => matches!(&*typed.ty, Type::Reference(_)),
        });
        let opaque = matches!(&sig.output, ReturnType::Type(_, output) if matches!(&**output, Type::ImplTrait(_)));
        if lends && opaque && attrs.iter().any(infers_output) {
            self.report.add(self.path, sig.ident.span().start().line, WHY);
        }
    }
}

/// 戻り値を `_` と書いた Flux の注釈か。
fn infers_output(attr: &Attribute) -> bool {
    let Meta::List(list) = &attr.meta else { return false };
    list.path.segments.last().is_some_and(|last| last.ident == "spec") && list.tokens.to_string().ends_with("-> _")
}

impl<'ast> Visit<'ast> for Opaque<'_> {
    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        self.judge(&node.attrs, &node.sig);
        syn::visit::visit_item_fn(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast ImplItemFn) {
        self.judge(&node.attrs, &node.sig);
        syn::visit::visit_impl_item_fn(self, node);
    }
}

const INFERRED: &str = "
impl Backs {
    #[flux_rs::spec(fn(&Self) -> _)]
    fn later(&self) -> impl Iterator<Item = u32> {
        self.later.iter().copied()
    }
}
";

pub(super) fn inferred(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/d3d9/device.rs", INFERRED);
}

#[cfg(test)]
mod tests {
    use super::{INFERRED, check};
    use crate::Report;

    /// 止まるのは、参照を受け取り、`impl Trait` をそのまま返し、注釈の戻り値が `_` のときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn only_an_inferred_opaque_output_of_a_borrow_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(INFERRED), 1);
        for (from, to, found) in [
            ("later(&self)", "later(backs: &Backs)", 1),
            ("later(&self)", "later(count: u32)", 0),
            ("impl Iterator<Item = u32>", "Option<impl Iterator<Item = u32>>", 0),
            ("impl Iterator<Item = u32>", "&[u32]", 0),
            ("    #[flux_rs::spec(fn(&Self) -> _)]\n", "", 0),
        ] {
            assert_eq!(count(&INFERRED.replace(from, to)), found, "{from} -> {to}");
        }
    }
}
