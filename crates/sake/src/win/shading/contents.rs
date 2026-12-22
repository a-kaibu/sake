//! 資源の中身と、まだしていない塗り方。
//!
//! Direct3D 11 の描画は、アプリが中身を読むまで答えに現れない。描く先の中身は、前の中身と塗る命令の列 ([`Pass`]) のまま持ち、
//! 誰かがバイトを読むときに初めて塗る。命令が標本する資源も、その時の中身の写し (分け持つだけ) を持つので、後で変わらない。
//! 描く先の全てを塗り替える命令は前の中身を手放すので、見えなくなった画面は塗らずに消える。

use std::cell::RefCell;
use std::rc::Rc;

use super::paint::Action;

/// 一つの列に溜める命令の数の限り。超えたら塗る。
const MOST_ACTIONS: usize = 4096;
/// 塗っていない中身が、別の塗っていない中身を続けて要る深さの限り。超えたら塗る。
const DEEPEST: usize = 64;

/// 資源の中身。写しは中身を分け持つ。
#[derive(Clone, Debug, Default)]
pub(in crate::win) struct Contents {
    /// 塗ると中身の求まる列と、描く先の番号。無ければ中身は [`Contents::ready`]。
    pending: Option<(Rc<Pass>, usize)>,
    /// 在るバイト。`pending` が在れば使わない。
    ready: Rc<Vec<u8>>,
}

/// 塗る前の描く先。
#[derive(Debug)]
enum Under {
    /// 前の中身。
    Old(Contents),
    /// 命令が全てを塗り替えるので要らない、バイト数だけの中身。
    Gone(usize),
}

/// 同じ描く先への命令の列。
#[derive(Debug)]
struct Pass {
    /// 続けて要る、塗っていない中身の深さ。
    depth: usize,
    /// 描く先のバイト数。
    sizes: Vec<usize>,
    /// 今の様子。
    state: RefCell<State>,
}

/// 列の様子。
#[derive(Debug)]
enum State {
    /// まだ塗っていない。
    Waiting(Vec<Under>, Vec<Action>),
    /// 塗った中身。
    Done(Vec<Rc<Vec<u8>>>),
}

impl Contents {
    /// 在るバイト `bytes` の中身。
    ///
    /// # 契約
    /// - 後: 読むと `bytes` @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: バイトはどの値でも
    pub(in crate::win) fn of(bytes: Vec<u8>) -> Self {
        Contents { pending: None, ready: Rc::new(bytes) }
    }

    /// バイト数。塗らずに分かる。
    ///
    /// # 契約
    /// - 後: [`Contents::bytes`] の長さ @test(passes_paint_only_what_is_read)
    pub(in crate::win) fn len(&self) -> usize {
        self.pending.as_ref().map_or(self.ready.len(), |(pass, at)| pass.sizes.get(*at).copied().unwrap_or(0))
    }

    /// 続けて要る、塗っていない中身の深さ。
    ///
    /// # 契約
    /// - 後: 在る中身は 0 @test(long_chains_are_painted)
    pub(super) fn depth(&self) -> usize {
        self.pending.as_ref().map_or(0, |(pass, _)| if matches!(&*pass.state.borrow(), State::Waiting(..)) { pass.depth } else { 0 })
    }

    /// 今のバイト。溜めた命令は塗る。
    ///
    /// # 契約
    /// - 後: 前の中身に命令を順に塗ったバイト。後で中身が変わっても、分け持ったバイトは変わらない @test(passes_paint_only_what_is_read)
    pub(in crate::win) fn bytes(&self) -> Rc<Vec<u8>> {
        self.pending.as_ref().map_or_else(|| Rc::clone(&self.ready), |(pass, at)| pass.settled(*at))
    }

    /// 書き換えられるバイト。溜めた命令は先に塗る。
    ///
    /// # 契約
    /// - 後: 自らだけの持つバイト。分け持った写しは変わらない @test(passes_paint_only_what_is_read)
    /// - 変える: self
    pub(in crate::win) fn bytes_mut(&mut self) -> &mut Vec<u8> {
        // 列を手放すと、他に持つ者の無いバイトは写さずに済む。
        if let Some((pass, at)) = self.pending.take() {
            self.ready = pass.settled(at);
        }
        Rc::make_mut(&mut self.ready)
    }

    /// 描く先 `targets` への命令 `action` を溜めた、新しい中身。`covers` は、命令が全てのバイトを塗り替える描く先。
    ///
    /// # 契約
    /// - 後: 読むと、前の中身に `action` を塗ったバイト。塗り替える描く先の前の中身は手放す @test(passes_paint_only_what_is_read) @test(long_chains_are_painted)
    pub(in crate::win) fn painted(targets: Vec<Contents>, covers: &[bool], action: Action) -> Vec<Contents> {
        if covers.iter().any(|covers| !covers) && Pass::extend(&targets, &action) {
            return targets;
        }
        let sizes: Vec<usize> = targets.iter().map(Contents::len).collect();
        let mut under = Vec::new();
        for (target, covers) in targets.into_iter().zip(covers) {
            under.push(if *covers { Under::Gone(target.len()) } else { Under::Old(target) });
        }
        let below = under.iter().map(|under| if let Under::Old(old) = under { old.depth() } else { 0 }).max().unwrap_or(0);
        let depth = below.max(action.depth()).saturating_add(1);
        let pass = Rc::new(Pass { depth, sizes, state: RefCell::new(State::Waiting(under, vec![action])) });
        let made: Vec<Contents> = (0..pass.sizes.len()).map(|at| Contents { pending: Some((Rc::clone(&pass), at)), ready: Rc::default() }).collect();
        if depth > DEEPEST {
            pass.settle();
        }
        made
    }
}

impl Pass {
    /// 描く先 `targets` がちょうど一つの列の全ての描く先で、他に写しが無ければ、その列に命令 `action` を足す。
    ///
    /// # 契約
    /// - 後: 足したら真。足さなければ何も変わらない @test(passes_paint_only_what_is_read)
    fn extend(targets: &[Contents], action: &Action) -> bool {
        let Some((pass, _)) = targets.first().and_then(|target| target.pending.as_ref()) else { return false };
        let own = |(at, target): (usize, &Contents)| target.pending.as_ref().is_some_and(|(other, place)| Rc::ptr_eq(pass, other) && *place == at);
        if targets.len() != pass.sizes.len() || Rc::strong_count(pass) != targets.len() || !targets.iter().enumerate().all(own) || action.depth() >= pass.depth {
            return false;
        }
        let mut state = pass.state.borrow_mut();
        let State::Waiting(_, actions) = &mut *state else { return false };
        if actions.len() >= MOST_ACTIONS {
            return false;
        }
        actions.push(action.clone());
        true
    }

    /// 溜めた命令を塗る。
    ///
    /// # 契約
    /// - 後: 列は塗った中身だけを持ち、前の中身と命令は手放した @test(passes_paint_only_what_is_read)
    fn settle(&self) {
        let (under, actions) = match &mut *self.state.borrow_mut() {
            State::Waiting(under, actions) => (std::mem::take(under), std::mem::take(actions)),
            State::Done(_) => return,
        };
        let mut planes: Vec<Vec<u8>> = Vec::new();
        for under in under {
            planes.push(match under {
                Under::Gone(size) => vec![0; size],
                Under::Old(old) => {
                    let bytes = old.bytes();
                    drop(old);
                    Rc::unwrap_or_clone(bytes)
                }
            });
        }
        for action in actions {
            action.paint(&mut planes);
        }
        *self.state.borrow_mut() = State::Done(planes.into_iter().map(Rc::new).collect());
    }

    /// 塗った `at` 番目の描く先。
    ///
    /// # 契約
    /// - 後: 塗り終えたバイト。描く先の外は 0 バイト @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: 番号はどの値でも (外は空)
    fn settled(&self, at: usize) -> Rc<Vec<u8>> {
        self.settle();
        match &*self.state.borrow() {
            State::Done(planes) => planes.get(at).map(Rc::clone).unwrap_or_default(),
            State::Waiting(..) => Rc::default(),
        }
    }
}
