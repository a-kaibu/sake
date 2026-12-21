//! 放して外す DLL と、その終わりの知らせの順 (guest/loadplug.golden)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::modules::{Module, breadth_first};

/// 今読み込んでいる DLL のうち、どの根からも import を辿って着かないもの。`edges` は DLL ごとに、根か (実行ファイルが import したか、
/// 読み込んだ数が 0 でない) と、import する DLL の番号。
///
/// # 契約
/// - 後: 根から `edges` を辿って着くものを除いた番号 (小さい順) @test(only_modules_reached_from_a_root_stay)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外のものは辿らない
#[flux_rs::spec(fn(&[(bool, Vec<usize>)]) -> Vec<usize>)]
fn unreached(edges: &[(bool, Vec<usize>)]) -> Vec<usize> {
    let roots: Vec<usize> = edges.iter().enumerate().filter(|(_, (root, _))| *root).map(|(index, _)| index).collect();
    let targets: Vec<Vec<usize>> = edges.iter().map(|(_, targets)| targets.clone()).collect();
    let reached = breadth_first(&roots, &targets);
    (0..edges.len()).filter(|index| !reached.contains(index)).collect()
}

/// `first` を放したときに終わりの知らせを送る順。`edges` は [`unreached`] と同じ。
///
/// `first` から import を並びの順に深さ優先で辿り、import する DLL が全て順に入ったものを入れる (guest/loadplug.golden の four.free:
/// plugwide、plugtop、plugbase、plugside)。
///
/// # 契約
/// - 拒む: `first` が根か `first` を import する DLL があるか、着かなくなる DLL が互いに import し合うなら `None` (その順は測っていない)
/// - 後: [`unreached`] の番号を一度ずつ、import する DLL が import される DLL より先に並ぶ順 @test(modules_leave_depth_first_after_their_importers)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外のものは辿らない
#[flux_rs::spec(fn(&[(bool, Vec<usize>)], usize) -> Option<Vec<usize>>)]
fn detach_order(edges: &[(bool, Vec<usize>)], first: usize) -> Option<Vec<usize>> {
    let mut order: Vec<usize> = Vec::new();
    let mut open = vec![first];
    while let Some(at) = open.pop() {
        let held = edges.iter().enumerate().any(|(index, (_, targets))| targets.contains(&at) && !order.contains(&index));
        if held || order.contains(&at) || edges.get(at).is_none_or(|(root, _)| *root) {
            continue;
        }
        order.push(at);
        open.extend(edges.get(at).into_iter().flat_map(|(_, targets)| targets.iter().rev()).copied());
    }
    (order.len() == unreached(edges).len()).then_some(order)
}

/// 読み込んだ DLL の [`unreached`] と [`detach_order`] の見る形。
///
/// # 契約
/// - 後: 並びの順に、根か (起動のときからあるか、読み込んだ数が 0 でない) と、import する読み込んだ DLL の番号
#[flux_rs::spec(fn(&[Module]) -> Vec<(bool, Vec<usize>)>)]
fn edges(modules: &[Module]) -> Vec<(bool, Vec<usize>)> {
    let index = |name: &String| modules.iter().position(|other| other.name == *name);
    modules.iter().map(|loaded| (loaded.pinned || loaded.loads != 0, loaded.needs.iter().filter_map(index).collect())).collect()
}

/// 終わりの知らせを送って外す DLL の名前 (送る順)。作れるのは [`leaving`] だけなので、順は必ず [`detach_order`]。
#[derive(Clone, Debug)]
pub(super) struct Leaving(Vec<String>);

impl Leaving {
    /// 送る順の名前。
    ///
    /// # 契約
    /// - 後: [`leaving`] の決めた順
    #[flux_rs::spec(fn(&Self) -> &[String])]
    pub(super) fn names(&self) -> &[String] {
        &self.0
    }

    /// 初めの知らせを受けた DLL (`told`) だけの順と、受けていない DLL。
    ///
    /// # 契約
    /// - 後: `told` にある名前は元の順のまま一つ目、他は二つ目 @test(sake::guests loadplug::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &[String]) -> (Self, Vec<String>))]
    pub(super) fn told(self, told: &[String]) -> (Self, Vec<String>) {
        let (seen, unseen) = self.0.into_iter().partition(|name| told.contains(name));
        (Self(seen), unseen)
    }
}

/// 読み込んだ数を減らした DLL `first` を放したときに、終わりの知らせを送る DLL。
///
/// # 契約
/// - 拒む: 着かなくなる DLL が互いに import し合うなら `Unsupported`
/// - 後: まだ着くなら空。他は [`detach_order`] の順 @test(sake::guests loadplug::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号は並びの中の位置で、外なら空
#[flux_rs::spec(fn(&[Module], &str, usize) -> Result<Leaving, End>)]
pub(super) fn leaving(modules: &[Module], api: &'static str, first: usize) -> Result<Leaving, End> {
    let edges = edges(modules);
    if !unreached(&edges).contains(&first) {
        return Ok(Leaving(Vec::new()));
    }
    let order = detach_order(&edges, first).ok_or(unsupported(api, Kernel32Case::ImportCycle))?;
    Ok(Leaving(order.into_iter().filter_map(|index| modules.get(index)).map(|loaded| loaded.name.clone()).collect()))
}

#[cfg(test)]
mod tests {
    use super::{detach_order, unreached};

    #[test]
    fn only_modules_reached_from_a_root_stay() {
        assert_eq!(unreached(&[]), Vec::<usize>::new());
        // 0 は根、1 は 0 の依存、2 と 3 は互いに import するが根から着かない。
        let edges = [(true, vec![1]), (false, vec![]), (false, vec![3]), (false, vec![2, 1])];
        assert_eq!(unreached(&edges), vec![2, 3]);
        // 根が無ければ全て。
        assert_eq!(unreached(&[(false, vec![1]), (false, vec![0])]), vec![0, 1]);
        // 並びの外の番号は辿らない。
        assert_eq!(unreached(&[(true, vec![7])]), Vec::<usize>::new());
    }

    #[test]
    fn modules_leave_depth_first_after_their_importers() {
        // guest/loadplug.c の four: 0 plugbase、1 plugtop (0)、2 plugside、3 plugwide (1, 2)。
        let four = [(false, vec![]), (false, vec![0]), (false, vec![]), (false, vec![1, 2])];
        assert_eq!(detach_order(&four, 3), Some(vec![3, 1, 0, 2]));
        // 0 が 1 と 2 を、1 が 2 を import する: 2 は、import する 0 と 1 の後に一度だけ。
        assert_eq!(detach_order(&[(false, vec![2, 1]), (false, vec![2]), (false, vec![])], 0), Some(vec![0, 1, 2]));
        // 根が import する DLL は残る。
        assert_eq!(detach_order(&[(true, vec![2]), (false, vec![2]), (false, vec![])], 1), Some(vec![1]));
        // 互いに import し合う DLL。
        assert_eq!(detach_order(&[(false, vec![1]), (false, vec![0])], 0), None);
        assert_eq!(detach_order(&[(false, vec![1]), (false, vec![2]), (false, vec![1])], 0), None);
        assert_eq!(detach_order(&[], 0), Some(Vec::new()));
    }
}
