//! 資源の中身と、まだしていない塗り方。
//!
//! Direct3D 11 の描画は、アプリが中身を読むまで答えに現れない。描く先の中身は、前の中身と塗る命令の列 ([`Pass`]) のまま持ち、
//! 誰かがバイトを読むときに初めて塗る。命令が標本する資源も、その時の中身の写し (分け持つだけ) を持つので、後で変わらない。
//! 描く先の全てを塗り替える命令は前の中身を手放すので、見えなくなった画面は塗らずに消える。

use std::rc::Rc;

use super::paint::Action;

/// 一つの列に溜める命令の一番多い数。越えたら、続きは新しい列にする。
const MOST_ACTIONS: usize = 4096;
/// 塗っていない列が続く一番多い深さ。越えたら塗る (読むときの呼び出しの深さと、手放せないバイトの量を限る)。
const DEEPEST: usize = 64;

/// 資源の中身。写しはバイトも命令も写さない。
#[derive(Clone, Debug, Default)]
pub(in crate::win) struct Contents {
    /// 塗っていないなら、命令の列と、その描く先の番号。
    pending: Option<(Rc<Pass>, usize)>,
    /// 塗っていない列が無いときのバイト。
    ready: Rc<Vec<u8>>,
}

/// 塗る前の描く先。
#[derive(Clone, Debug)]
enum Under {
    /// 前の中身の上に塗る。
    Old(Contents),
    /// 全て塗り替えるので、大きさだけ残した。
    Gone(usize),
}

/// 同じ描く先に続けて塗る命令の列。
#[derive(Clone, Debug)]
struct Pass {
    /// 続けて要る、塗っていない列の数。
    depth: usize,
    /// 塗る前の描く先。
    under: Vec<Under>,
    /// 塗る命令。
    actions: Vec<Action>,
}

/// 一度の読み出しで塗った列。二つ以上の命令が標本する列も、一度しか塗らない。
#[derive(Debug, Default)]
pub(super) struct Painter {
    /// 塗った列と、描く先ごとのバイト。
    done: Vec<(Rc<Pass>, Vec<Rc<Vec<u8>>>)>,
}

impl Contents {
    /// 在るバイト `bytes` の中身。
    ///
    /// # 契約
    /// - 後: 読むと `bytes` @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: バイトはどの値でも
    #[flux_rs::spec(fn(Vec<u8>) -> Self)]
    pub(in crate::win) fn of(bytes: Vec<u8>) -> Self {
        Contents { pending: None, ready: Rc::new(bytes) }
    }

    /// バイト数。塗らずに分かる。
    ///
    /// # 契約
    /// - 後: [`Contents::bytes`] の長さ @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(in crate::win) fn len(&self) -> usize {
        match &self.pending {
            None => self.ready.len(),
            Some((pass, at)) => pass.under.get(*at).map_or(0, Under::len),
        }
    }

    /// 続けて要る、塗っていない中身の深さ。
    ///
    /// # 契約
    /// - 後: 在る中身は 0 @test(long_chains_are_painted)
    ///
    /// 篩型で絞らない: 深さはどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(super) fn depth(&self) -> usize {
        self.pending.as_ref().map_or(0, |(pass, _)| pass.depth)
    }

    /// 今のバイト。溜めた命令は塗る。
    ///
    /// # 契約
    /// - 後: 前の中身に命令を順に塗ったバイト。中身は変わらない @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: バイトはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Rc<Vec<u8>>)]
    pub(in crate::win) fn bytes(&self) -> Rc<Vec<u8>> {
        Painter::default().bytes(self)
    }

    /// 溜めた命令を塗り、塗ったバイトを持つ。
    ///
    /// # 契約
    /// - 後: [`Contents::bytes`] は変わらず、深さは 0 @test(passes_paint_only_what_is_read)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self))]
    pub(in crate::win) fn settle(&mut self) {
        if self.pending.is_some() {
            *self = Contents { pending: None, ready: self.bytes() };
        }
    }

    /// 今のバイトを `act` で書き換える。溜めた命令は先に塗る。
    ///
    /// # 契約
    /// - 後: `act` の書いたバイト。分け持った写しは変わらない @test(passes_paint_only_what_is_read)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイトはどの値でも (渡すだけ)
    #[flux_rs::spec(fn<R, F>(&mut Self, F) -> R)]
    pub(in crate::win) fn change<R, F: FnOnce(&mut Vec<u8>) -> R>(&mut self, act: F) -> R {
        self.settle();
        act(Rc::make_mut(&mut self.ready))
    }

    /// 描く先 `targets` への命令 `action` を溜めた、新しい中身。`covers` は、命令が全てのバイトを塗り替える描く先。
    ///
    /// # 契約
    /// - 後: 読むと、前の中身に `action` を塗ったバイト。塗り替える描く先の前の中身は手放す @test(passes_paint_only_what_is_read) @test(long_chains_are_painted)
    #[flux_rs::spec(fn(Vec<Contents>, &[bool], Action) -> Vec<Contents>)]
    pub(in crate::win) fn painted(targets: Vec<Contents>, covers: &[bool], action: Action) -> Vec<Contents> {
        let count = targets.len();
        let pass = match if covers.contains(&false) { Pass::extended(targets, action) } else { Err((targets, action)) } {
            Ok(pass) => pass,
            Err((targets, action)) => Pass::new(targets, covers, action),
        };
        let deep = pass.depth > DEEPEST;
        let pass = Rc::new(pass);
        let mut made = Vec::new();
        for at in 0..count {
            made.push(Contents { pending: Some((Rc::clone(&pass), at)), ready: Rc::default() });
        }
        if deep {
            let mut painter = Painter::default();
            for contents in &mut made {
                *contents = Contents { pending: None, ready: painter.bytes(contents) };
            }
        }
        made
    }
}

impl Under {
    /// 描く先のバイト数。
    ///
    /// # 契約
    /// - 後: 前の中身の長さ @test(passes_paint_only_what_is_read)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn len(&self) -> usize {
        match self {
            Under::Old(old) => old.len(),
            Under::Gone(size) => *size,
        }
    }
}

impl Pass {
    /// 描く先 `targets` への命令 `action` の列。
    ///
    /// # 契約
    /// - 後: `covers` の描く先は前の中身を持たない。深さは要る列の一つ上 @test(passes_paint_only_what_is_read) @test(long_chains_are_painted)
    #[flux_rs::spec(fn(Vec<Contents>, &[bool], Action) -> Self)]
    fn new(targets: Vec<Contents>, covers: &[bool], action: Action) -> Self {
        let mut depth = action.depth();
        let mut under = Vec::new();
        for (target, covers) in targets.into_iter().zip(covers) {
            if *covers {
                under.push(Under::Gone(target.len()));
            } else {
                depth = depth.max(target.depth());
                under.push(Under::Old(target));
            }
        }
        Pass { depth: depth.saturating_add(1), under, actions: vec![action] }
    }

    /// 描く先 `targets` がちょうど一つの列の全ての描く先で、他に写しが無ければ、その列に命令 `action` を足した列。
    ///
    /// # 契約
    /// - 拒む: 描く先が一つの列の全てでないか、写しがあるか、命令が列より深いか、列が長ければ、渡した物を返す
    /// - 後: 足した列は前の中身と命令を受け継ぐ @test(passes_paint_only_what_is_read)
    #[flux_rs::spec(fn(Vec<Contents>, Action) -> Result<Self, (Vec<Contents>, Action)>)]
    fn extended(mut targets: Vec<Contents>, action: Action) -> Result<Self, (Vec<Contents>, Action)> {
        let Some((pass, _)) = targets.first().and_then(|target| target.pending.clone()) else { return Err((targets, action)) };
        let mut own = targets.len() == pass.under.len();
        for (at, target) in targets.iter().enumerate() {
            own &= target.pending.as_ref().is_some_and(|(other, place)| Rc::ptr_eq(&pass, other) && *place == at);
        }
        // 数えた一つは、上で取った写し。
        if !own || Rc::strong_count(&pass) != targets.len().saturating_add(1) || action.depth() >= pass.depth || pass.actions.len() >= MOST_ACTIONS {
            return Err((targets, action));
        }
        targets.clear();
        let mut pass = Rc::unwrap_or_clone(pass);
        pass.actions.push(action);
        Ok(pass)
    }
}

impl Painter {
    /// 中身 `contents` のバイト。
    ///
    /// # 契約
    /// - 後: [`Contents::bytes`] の答え。塗った列は覚える @test(passes_paint_only_what_is_read)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイトはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &Contents) -> Rc<Vec<u8>>)]
    pub(super) fn bytes(&mut self, contents: &Contents) -> Rc<Vec<u8>> {
        let Some((pass, at)) = &contents.pending else { return Rc::clone(&contents.ready) };
        for (done, planes) in &self.done {
            if Rc::ptr_eq(done, pass) {
                return planes.get(*at).map(Rc::clone).unwrap_or_default();
            }
        }
        let mut planes = Vec::new();
        for under in &pass.under {
            planes.push(match under {
                Under::Gone(size) => vec![0; *size],
                Under::Old(old) => Rc::unwrap_or_clone(self.bytes(old)),
            });
        }
        for action in &pass.actions {
            action.paint(self, &mut planes);
        }
        let planes: Vec<Rc<Vec<u8>>> = planes.into_iter().map(Rc::new).collect();
        let made = planes.get(*at).map(Rc::clone).unwrap_or_default();
        self.done.push((Rc::clone(pass), planes));
        made
    }
}
