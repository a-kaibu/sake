//! 破棄の判断を、Windows の規則を再帰のまま書いたもの ([`Rule`]) と比べる。
//!
//! 規則は Windows 実機 guest/destroynest.golden の全ての行と同じ順を作る (sake::guests の destroynest が sake の順を実機と比べる)。
//! ここでは、もっと大きい木の、手続きが何度も割り込む破棄で、二つの順が同じことを確かめる。

use std::collections::BTreeMap;

use proptest::prelude::*;

use super::{Destruction, Next, Stage, Told, advance, start};
use crate::end::End;
use crate::win::gdi32::windowed::{Reach, WindowSurfaces};
use crate::win::user32::api::{WM_DESTROY, WM_NCDESTROY, WM_UAHDESTROYWINDOW};
use crate::win::user32::child::WM_PARENTNOTIFY;
use crate::win::user32::seq::{Effect, Step};
use crate::win::user32::seat::tests::{rect, window};
use crate::win::user32::{Family, Hwnd, Life, User, family};

/// WM_DESTROY を送っている途中の保存 (保存の形式 1)。
const TELLING: &[u8] = &[115, 97, 107, 101, 1, 1, 1, 1, 2, 2, 1, 9, 3, 16, 3, 14, 1, 1, 2, 2, 5, 1, 5, 2, 172, 2, 3, 2, 2, 0, 4, 1, 1];
/// WM_NCDESTROY を送っている途中の保存 (保存の形式 1)。
const FREEING: &[u8] = &[115, 97, 107, 101, 1, 1, 1, 1, 2, 0, 3, 8, 5, 6, 1, 4, 1, 1, 1, 2, 4, 1, 0];

/// 手続きがメッセージの間にすること。数は、在るウィンドウの番号の順の位置 (ウィンドウの数で割った余り)。
#[derive(Clone, Copy, Debug)]
enum Act {
    Nothing,
    Destroy(usize),
    Create(usize),
    Lower(usize),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        3 => Just(Act::Nothing),
        2 => any::<usize>().prop_map(Act::Destroy),
        1 => any::<usize>().prop_map(Act::Create),
        1 => any::<usize>().prop_map(Act::Lower),
    ]
}

/// ウィンドウの木。
trait Tree {
    /// 在るウィンドウ (番号の順)。
    fn windows(&self) -> Vec<Hwnd>;
    /// `hwnd` が WM_NCDESTROY を待っているか。
    fn freeing(&self, hwnd: Hwnd) -> bool;
    /// `parent` の子の並びの終わりに子を作る。
    fn create(&mut self, parent: Option<Hwnd>);
    /// `hwnd` を兄弟の一番下へ下げる。
    fn lower(&mut self, hwnd: Hwnd);
    /// DestroyWindow。
    fn destroy(&mut self, hwnd: Hwnd, guest: &mut Guest<'_>) -> Result<(), End>;
}

/// ゲストの手続き: 届いたメッセージを覚え、一つ受けるごとに `acts` を一つする。
struct Guest<'a> {
    acts: std::iter::Copied<std::slice::Iter<'a, Act>>,
    heard: Vec<(Hwnd, u32)>,
}

impl Guest<'_> {
    fn hear(&mut self, tree: &mut impl Tree, to: Hwnd, message: u32) -> Result<(), End> {
        self.heard.push((to, message));
        let windows = tree.windows();
        let pick = |at: usize| at.checked_rem(windows.len()).and_then(|at| windows.get(at)).copied();
        match self.acts.next().unwrap_or(Act::Nothing) {
            Act::Nothing => {}
            Act::Destroy(at) => {
                if let Some(hwnd) = pick(at) {
                    tree.destroy(hwnd, self)?;
                }
            }
            // 木から外したウィンドウの下には作れず、外したウィンドウは並べ替えられない。
            Act::Create(at) => {
                if let Some(parent) = pick(at).filter(|parent| !tree.freeing(*parent)) {
                    tree.create(Some(parent));
                }
            }
            Act::Lower(at) => {
                if let Some(hwnd) = pick(at).filter(|hwnd| !tree.freeing(*hwnd)) {
                    tree.lower(hwnd);
                }
            }
        }
        Ok(())
    }
}

/// sake のウィンドウの表と、gdi32 の面の表。
struct Real {
    user: User,
    surfaces: WindowSurfaces,
}

impl Tree for Real {
    fn windows(&self) -> Vec<Hwnd> {
        self.user.windows.keys().copied().collect()
    }

    fn freeing(&self, hwnd: Hwnd) -> bool {
        self.user.windows.get(&hwnd).is_some_and(|window| window.life == Life::Freeing)
    }

    fn create(&mut self, parent: Option<Hwnd>) {
        let hwnd = self.user.take_hwnd().expect("番号");
        let family = parent.map_or(Family::Top, |parent| Family::Child { parent, id: 1 });
        self.user.open(&mut self.surfaces, hwnd, window(rect(0, 0, 10, 10), 0, family, Vec::new()));
        if let Some(parent) = parent.and_then(|parent| self.user.windows.get_mut(parent)) {
            parent.children.push(hwnd);
        }
    }

    fn lower(&mut self, hwnd: Hwnd) {
        if family::next_sibling(&self.user, hwnd).is_some()
            && let Some(Family::Child { parent, .. }) = self.user.windows.get(&hwnd).map(|window| window.family)
        {
            family::unlink(&mut self.user, hwnd);
            self.user.windows.get_mut(parent).expect("親").children.push(hwnd);
        }
    }

    fn destroy(&mut self, hwnd: Hwnd, guest: &mut Guest<'_>) -> Result<(), End> {
        let mut turn = start(&self.user, hwnd, 1);
        loop {
            let then = match turn.next {
                Next::Finished(done) => {
                    assert_eq!(done, 1);
                    return Ok(());
                }
                Next::Announce { then, .. } => then,
                Next::Sequence { steps, then } => {
                    // 列は、もう無い宛先を飛ばす ([`crate::win::user32::seq`])。
                    for step in steps {
                        if let Step::Send(send) = &step
                            && send.message == WM_PARENTNOTIFY
                            && self.user.windows.contains_key(&send.hwnd)
                        {
                            guest.hear(self, send.hwnd, WM_PARENTNOTIFY)?;
                        }
                        if let Step::Effect(Effect::Hide(hidden) | Effect::HideChild(hidden)) = step
                        {
                            self.user.set_visible(&mut self.surfaces, hidden, Reach::Hidden);
                        }
                    }
                    then
                }
                Next::Send { to, message, then } => {
                    guest.hear(self, to, message)?;
                    then
                }
            };
            // 手続きが戻るのを待つ間に保存して読み戻しても、続きは変わらない。
            let then: Destruction = sake_save::read(&sake_save::write(&*then)).expect("保存");
            turn = advance((&mut self.user, &mut self.surfaces), Box::new(then), |_| true)?;
        }
    }
}

/// 規則のウィンドウ。
#[derive(Default)]
struct Node {
    parent: Option<Hwnd>,
    children: Vec<Hwnd>,
    freeing: bool,
}

/// Windows の規則を、手続きの呼び出しも含めて再帰のまま書いたもの。
struct Rule {
    nodes: BTreeMap<Hwnd, Node>,
    /// 番号の出どころ (sake の側と同じ順に出す)。
    numbers: User,
}

impl Rule {
    fn siblings(&mut self, hwnd: Hwnd) -> Option<&mut Vec<Hwnd>> {
        let parent = self.nodes.get(&hwnd)?.parent?;
        Some(&mut self.nodes.get_mut(&parent)?.children)
    }

    fn after(&mut self, hwnd: Hwnd) -> Option<Hwnd> {
        self.siblings(hwnd)?.iter().copied().skip_while(|other| *other != hwnd).nth(1)
    }

    fn tell(&mut self, hwnd: Hwnd, guest: &mut Guest<'_>) -> Result<(), End> {
        guest.hear(self, hwnd, WM_DESTROY)?;
        let mut at = self.nodes.get(&hwnd).and_then(|node| node.children.first().copied());
        while let Some(child) = at {
            let next = self.after(child);
            self.tell(child, guest)?;
            at = next.filter(|next| self.nodes.contains_key(next));
        }
        Ok(())
    }

    fn free(&mut self, hwnd: Hwnd, guest: &mut Guest<'_>) -> Result<(), End> {
        if let Some(siblings) = self.siblings(hwnd) {
            siblings.retain(|other| *other != hwnd);
        }
        if let Some(node) = self.nodes.get_mut(&hwnd) {
            node.freeing = true;
        }
        while let Some(child) = self.nodes.get(&hwnd).and_then(|node| node.children.first().copied()) {
            self.free(child, guest)?;
        }
        if self.nodes.contains_key(&hwnd) {
            guest.hear(self, hwnd, WM_NCDESTROY)?;
            self.nodes.remove(&hwnd);
        }
        Ok(())
    }
}

impl Tree for Rule {
    fn windows(&self) -> Vec<Hwnd> {
        self.nodes.keys().copied().collect()
    }

    fn freeing(&self, hwnd: Hwnd) -> bool {
        self.nodes.get(&hwnd).is_some_and(|node| node.freeing)
    }

    fn create(&mut self, parent: Option<Hwnd>) {
        let hwnd = self.numbers.take_hwnd().expect("番号");
        self.nodes.insert(hwnd, Node { parent, ..Node::default() });
        if let Some(siblings) = self.siblings(hwnd) {
            siblings.push(hwnd);
        }
    }

    fn lower(&mut self, hwnd: Hwnd) {
        if self.after(hwnd).is_some()
            && let Some(siblings) = self.siblings(hwnd)
        {
            siblings.retain(|other| *other != hwnd);
            siblings.push(hwnd);
        }
    }

    fn destroy(&mut self, hwnd: Hwnd, guest: &mut Guest<'_>) -> Result<(), End> {
        guest.hear(self, hwnd, WM_UAHDESTROYWINDOW)?;
        if let Some(parent) = self.nodes.get(&hwnd).and_then(|node| node.parent)
            && self.nodes.contains_key(&parent)
        {
            guest.hear(self, parent, WM_PARENTNOTIFY)?;
        }
        if self.nodes.contains_key(&hwnd) {
            self.tell(hwnd, guest)?;
        }
        if self.nodes.contains_key(&hwnd) {
            self.free(hwnd, guest)?;
        }
        Ok(())
    }
}

/// 根と、`parents` の順に足した子の木を壊す。届いたメッセージを順に返す。数は、前に足したウィンドウの位置。
fn destroyed(tree: &mut impl Tree, parents: &[usize], acts: &[Act]) -> Result<Vec<(Hwnd, u32)>, End> {
    tree.create(None);
    for at in parents {
        let windows = tree.windows();
        tree.create(at.checked_rem(windows.len()).and_then(|at| windows.get(at)).copied());
    }
    let root = *tree.windows().first().expect("根");
    let mut guest = Guest { acts: acts.iter().copied(), heard: Vec::new() };
    tree.destroy(root, &mut guest)?;
    Ok(guest.heard)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    /// 手続きがメッセージの間に壊しても、作っても、並べ替えても、判断は再帰の規則と同じ順に送り、終わればどのウィンドウも残らない。
    #[test]
    fn the_turns_follow_the_recursion(parents in proptest::collection::vec(any::<usize>(), 0..9), acts in proptest::collection::vec(act(), 0..24)) {
        let mut real = Real { user: User::new(crate::run::Screen::Xga), surfaces: WindowSurfaces::new(crate::run::Screen::Xga) };
        let mut rule = Rule { nodes: BTreeMap::new(), numbers: User::new(crate::run::Screen::Xga) };
        let got = destroyed(&mut real, &parents, &acts);
        let want = destroyed(&mut rule, &parents, &acts);
        prop_assert_eq!(got, want);
        prop_assert!(real.user.windows.is_empty(), "残った: {:?}", real.user.windows.keys());
    }
}

/// 前の版の sake が書いた破棄の途中を読める。並べ方が変わればここで分かる (前の保存を読めるまま、新しい行を足す)。
#[test]
fn an_older_save_still_opens() {
    let after = vec![Hwnd(5), Hwnd(300)];
    let telling = Destruction { hwnd: Hwnd(1), owners: vec![Hwnd(9)], stage: Stage::Telling { at: Hwnd(2), after, told: Told::Rendered }, done: 1 };
    let freeing = Destruction { hwnd: Hwnd(1), owners: Vec::new(), stage: Stage::Freeing(vec![Hwnd(1), Hwnd(2)]), done: 0 };
    for (state, bytes) in [(telling, TELLING), (freeing, FREEING)] {
        assert_eq!(sake_save::write(&state), bytes);
        assert_eq!(sake_save::read(bytes), Ok(state));
    }
}

/// 手続きが何もしなければ、WM_DESTROY は親が先、WM_NCDESTROY は子が先に届く。
#[test]
fn an_undisturbed_tree_leaves_parent_first_then_child_first() {
    let mut real = Real { user: User::new(crate::run::Screen::Xga), surfaces: WindowSurfaces::new(crate::run::Screen::Xga) };
    let heard = destroyed(&mut real, &[0, 1, 0], &[]).expect("測った形");
    let root = heard.first().expect("根").0.0;
    let [a, b, c, d] = [0, 2, 4, 6].map(|at| Hwnd(root + at));
    let mut want = vec![(a, WM_UAHDESTROYWINDOW)];
    want.extend([a, b, c, d].map(|hwnd| (hwnd, WM_DESTROY)));
    want.extend([c, b, d, a].map(|hwnd| (hwnd, WM_NCDESTROY)));
    assert_eq!(heard, want);
}
