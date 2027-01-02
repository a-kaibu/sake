//! `+load` を呼ぶ順。dyld は、後回しにしないクラスを上のクラスから呼び、その後でカテゴリを一覧の順に呼ぶ
//! (objc4 の `schedule_class_load` と `call_load_methods`)。

use sake_macho::{Class, Load, Method, Objc, Target};
use sake_ordered::BTreeSet;

/// 一つの `+load` の呼び出し。番地は置いた後の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loading {
    /// 受け手のクラス。
    pub class: u64,
    /// 実装。
    pub imp: u64,
}

/// クラス `at` の実行ファイルの定義。
fn defined<'a, 'b>(objc: &'a Objc<'b>, at: u64) -> Option<&'a Class<'b>> {
    objc.classes.iter().find(|class| class.at == at)
}

/// `methods` の `load` の実装。
fn load_of(methods: &[Method<'_>]) -> Option<u64> {
    methods.iter().find(|method| method.name == b"load").map(|method| method.imp)
}

/// `class` と、後回しにしない上のクラスを、上から `order` に足す。
fn schedule<'a, 'b>(objc: &'a Objc<'b>, class: &'a Class<'b>, listed: &BTreeSet<u64>, seen: &mut BTreeSet<u64>, order: &mut Vec<&'a Class<'b>>) {
    if !seen.insert(class.at) {
        return;
    }
    let parent = match class.superclass {
        Some(Target::Local(above)) => defined(objc, above),
        Some(Target::Import { .. }) | None => None,
    };
    if let Some(parent) = parent {
        schedule(objc, parent, listed, seen, order);
    }
    if listed.contains(&class.at) {
        order.push(class);
    }
}

/// `objc` を `slide` だけずらして置くときの `+load` の呼び出し。`import` は取り込みの番号からの番地。
///
/// # Errors
/// 番地を決められないクラスを持つカテゴリは、その取り込みの番号。
pub fn load_methods(objc: &Objc<'_>, slide: u64, import: impl Fn(usize) -> Option<u64>) -> Result<Vec<Loading>, usize> {
    let moved = |at: u64| at.wrapping_add(slide);
    let mut listed = BTreeSet::new();
    for load in &objc.loads {
        if let Load::Class(at) = load {
            listed.insert(*at);
        }
    }
    let mut seen = BTreeSet::new();
    let mut classes = Vec::new();
    for load in &objc.loads {
        let class = match load {
            Load::Class(at) => defined(objc, *at),
            Load::Category(_) => None,
        };
        if let Some(class) = class {
            schedule(objc, class, &listed, &mut seen, &mut classes);
        }
    }
    let mut calls = Vec::new();
    for class in classes {
        if let Some(imp) = load_of(&class.class_methods) {
            calls.push(Loading { class: moved(class.at), imp: moved(imp) });
        }
    }
    for load in &objc.loads {
        let Load::Category(number) = load else { continue };
        let Some(category) = objc.categories.get(*number) else { continue };
        let Some(imp) = load_of(&category.class_methods) else { continue };
        let class = match category.class {
            Target::Local(at) => moved(at),
            Target::Import { import: number, addend } => import(number).ok_or(number)?.wrapping_add(addend),
        };
        calls.push(Loading { class, imp: moved(imp) });
    }
    Ok(calls)
}

#[cfg(test)]
mod tests;
