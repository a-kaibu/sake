//! 放して外す DLL と、その終わりの知らせの順 (guest/loadplug.golden)。

use sake_kernel32_core::cases::Kernel32Case;
use sake_save::Save;
use sake_winapi::step::Halt;

use super::Module;

#[cfg(test)]
pub(super) mod tests;

/// DLL 一つの、残るかの決め手: 読み込みだけで残るか (起動のときに読み込んだか、読み込んだ数が 0 でない) と、import する DLL の番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub(super) root: bool,
    pub(super) targets: Vec<usize>,
}

/// 根から import を辿って着く DLL か。番号の順。
fn reached(edges: &[Edge]) -> Vec<bool> {
    let mut reached = vec![false; edges.len()];
    let mut open = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        if edge.root {
            open.push(index);
        }
    }
    while let Some(at) = open.pop() {
        let Some(seen) = reached.get_mut(at) else { continue };
        if *seen {
            continue;
        }
        *seen = true;
        if let Some(edge) = edges.get(at) {
            open.extend_from_slice(&edge.targets);
        }
    }
    reached
}

/// `first` を放したときに終わりの知らせを送る順。
///
/// `first` から import を並びの順に深さ優先で辿り、import する DLL が全て順に入ったものを入れる (guest/loadplug.golden の four.free:
/// plugwide、plugtop、plugbase、plugside)。
///
/// # 契約
/// - 拒む: `first` を import する DLL があるか、着かなくなる DLL が互いに import し合うなら `None` (その順は測っていない)
/// - 後: 根から着く `first` なら空。他は、根から着かない番号を一度ずつ、import する DLL が import される DLL より先に並ぶ順 @test(modules_leave_once_after_their_importers) @test(the_measured_orders_are_kept)
fn detach_order(edges: &[Edge], first: usize) -> Option<Vec<usize>> {
    let reached = reached(edges);
    if reached.get(first) != Some(&false) {
        return Some(Vec::new());
    }
    let mut order: Vec<usize> = Vec::new();
    let mut open = vec![first];
    while let Some(at) = open.pop() {
        let Some(edge) = edges.get(at) else { continue };
        if edge.root || order.contains(&at) || held(edges, &order, at) {
            continue;
        }
        order.push(at);
        for target in edge.targets.iter().rev() {
            open.push(*target);
        }
    }
    (order.len() == reached.iter().filter(|seen| !**seen).count()).then_some(order)
}

/// `at` を import する DLL のうち、まだ `order` に入っていないものがあるか。
fn held(edges: &[Edge], order: &[usize], at: usize) -> bool {
    for (index, edge) in edges.iter().enumerate() {
        if edge.targets.contains(&at) && !order.contains(&index) {
            return true;
        }
    }
    false
}

/// 読み込んだ DLL の [`Edge`]。
fn edges<I>(modules: &[Module<I>]) -> Vec<Edge> {
    let mut out = Vec::new();
    for module in modules {
        let mut targets = Vec::new();
        for name in &module.needs {
            if let Some(index) = modules.iter().position(|other| other.name == *name) {
                targets.push(index);
            }
        }
        out.push(Edge { root: module.root(), targets });
    }
    out
}

/// 終わりの知らせを送って外す DLL の名前 (送る順)。作れるのは [`leaving`] だけなので、順は必ず [`detach_order`]。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Leaving(Vec<String>);

impl Leaving {
    /// 送る順の名前。
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.0
    }

    /// 初めの知らせを受けた DLL (`told`) だけの順と、受けていない DLL。
    ///
    /// # 契約
    /// - 後: `told` にある名前は元の順のまま一つ目、他は二つ目 @test(any_loads_and_frees_keep_the_counted_modules) @test(sake::guests loadplug::the_default_host_matches_windows)
    #[must_use]
    pub fn told(self, told: &[String]) -> (Self, Vec<String>) {
        let (mut seen, mut unseen) = (Vec::new(), Vec::new());
        for name in self.0 {
            if told.contains(&name) { seen.push(name) } else { unseen.push(name) }
        }
        (Self(seen), unseen)
    }
}

/// 読み込んだ数を減らした DLL `first` を放したときに、終わりの知らせを送る DLL。
pub(super) fn leaving<I>(modules: &[Module<I>], first: usize) -> Result<Leaving, Halt> {
    let Some(order) = detach_order(&edges(modules), first) else { return Err(Halt::Refused(Kernel32Case::ImportCycle.into())) };
    let mut names = Vec::new();
    for index in order {
        if let Some(module) = modules.get(index) {
            names.push(module.name.clone());
        }
    }
    Ok(Leaving(names))
}
