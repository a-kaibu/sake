//! 名前を集めて、道筋を別名で解く。

use std::collections::{BTreeMap, BTreeSet};

use syn::spanned::Spanned;
use syn::visit::Visit;

/// 内部可変の型の名前 (`Atomic` で始まる名前も)。
const INTERIOR: [&str; 9] = ["Mutex", "RwLock", "Cell", "RefCell", "UnsafeCell", "OnceLock", "LazyLock", "OnceCell", "LazyCell"];

/// 一つ目の集め: use の別名、use の木の葉、型の別名。
#[derive(Default)]
pub(super) struct Names {
    /// 名前から、その名前が指す道筋。
    pub(super) aliases: BTreeMap<String, String>,
    /// use の木の葉の道筋 (glob は `::*` で終わる)。
    pub(super) leaves: Vec<(usize, String)>,
    /// 型の別名 (`type A = ..;`) の名前と、右辺に出る道筋。
    pub(super) types: Vec<(String, Vec<String>)>,
}

impl Names {
    /// use の木 `tree` を `prefix` の下で広げる。
    fn tree(&mut self, line: usize, prefix: &[String], tree: &syn::UseTree) {
        let joined = |name: &str| if name == "self" { prefix.join("::") } else { prefix.iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join("::") };
        match tree {
            syn::UseTree::Path(next) => {
                let mut longer = prefix.to_vec();
                longer.push(next.ident.to_string());
                self.tree(line, &longer, &next.tree);
            }
            syn::UseTree::Name(name) => {
                let full = joined(&name.ident.to_string());
                let own = if name.ident == "self" { prefix.last().cloned().unwrap_or_default() } else { name.ident.to_string() };
                self.aliases.insert(own, full.clone());
                self.leaves.push((line, full));
            }
            syn::UseTree::Rename(rename) => {
                let full = joined(&rename.ident.to_string());
                if rename.rename != "_" {
                    self.aliases.insert(rename.rename.to_string(), full.clone());
                }
                self.leaves.push((line, full));
            }
            syn::UseTree::Glob(_) => self.leaves.push((line, format!("{}::*", prefix.join("::")))),
            syn::UseTree::Group(group) => group.items.iter().for_each(|item| self.tree(line, prefix, item)),
        }
    }

    /// 別名の右辺の別名を解いた表。
    pub(super) fn resolved(&self) -> BTreeMap<String, String> {
        let mut out = self.aliases.clone();
        for _ in 0..8 {
            let next: BTreeMap<String, String> = out.iter().map(|(name, path)| (name.clone(), resolve_except(&out, path, name))).collect();
            if next == out {
                break;
            }
            out = next;
        }
        out
    }
}

impl<'ast> Visit<'ast> for Names {
    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        self.tree(node.span().start().line, &[], &node.tree);
    }

    fn visit_item_extern_crate(&mut self, node: &'ast syn::ItemExternCrate) {
        let name = node.rename.as_ref().map_or_else(|| node.ident.to_string(), |(_, rename)| rename.to_string());
        self.aliases.insert(name, node.ident.to_string());
        self.leaves.push((node.span().start().line, node.ident.to_string()));
    }

    fn visit_item_type(&mut self, node: &'ast syn::ItemType) {
        let mut paths = TypePaths::default();
        paths.visit_type(&node.ty);
        self.types.push((node.ident.to_string(), paths.found));
        syn::visit::visit_item_type(self, node);
    }
}

/// 型の中の道筋。
#[derive(Default)]
pub(super) struct TypePaths {
    pub(super) found: Vec<String>,
}

impl<'ast> Visit<'ast> for TypePaths {
    fn visit_path(&mut self, node: &'ast syn::Path) {
        self.found.push(path_text(node));
        syn::visit::visit_path(self, node);
    }
}

/// `path` の区切りを `::` でつないだもの (先頭の `::` は落とす)。
pub(super) fn path_text(path: &syn::Path) -> String {
    path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>().join("::")
}

/// `path` の先頭の名前を別名の表で解く。
pub(super) fn resolve(aliases: &BTreeMap<String, String>, path: &str) -> String {
    resolve_except(aliases, path, "")
}

/// `path` の先頭の名前を、名前 `own` 以外の別名で解く (別名が自分を指す `use std;` を解き続けない)。
fn resolve_except(aliases: &BTreeMap<String, String>, path: &str, own: &str) -> String {
    let (head, rest) = path.split_once("::").map_or((path, None), |(head, rest)| (head, Some(rest)));
    match aliases.get(head) {
        Some(target) if head != own && target != head => rest.map_or_else(|| target.clone(), |rest| format!("{target}::{rest}")),
        Some(_) | None => path.to_owned(),
    }
}

/// 道筋が内部可変の型を指すか。
pub(super) fn interior_path(path: &str, interior: &BTreeSet<String>) -> bool {
    path.split("::").any(|segment| segment.starts_with("Atomic") || INTERIOR.contains(&segment) || interior.contains(segment))
}

/// 内部可変の型を右辺に持つ型の別名 (別名の別名も)。
pub(super) fn interior_types(types: &[(String, Vec<String>)], aliases: &BTreeMap<String, String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for _ in 0..=types.len() {
        let before = out.len();
        for (name, paths) in types {
            if paths.iter().any(|path| interior_path(&resolve(aliases, path), &out)) {
                out.insert(name.clone());
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}
