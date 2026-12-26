//! `switch` を落とす。

use sake_num::{Absent, OrAbsent as _};
use crate::lower::flow::{Frame, Hint, Path};
use crate::lower::ending::{End, ends, skips};
use sake_shader::preprocess::Place;
use crate::reader::span;
use crate::tree::{Expr, Group};
use crate::lower::code::{Cell, Op, Step};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::{Lower, Stuck};

/// `switch` の組の命令 `steps` が、値の決まる所と `break` だけなら真。
///
/// # 契約
/// - 後: 値の決まる所と `break` だけなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> bool)]
const fn empty(steps: &[Step]) -> bool {
    let Some((first, rest)) = steps.split_first() else { return false };
    let Some((second, rest)) = rest.split_first() else { return false };
    rest.is_empty() && matches!(first, Step::Hole(_)) && matches!(second, Step::Break)
}

impl<'a> Lower<'a> {
    /// `switch` の組の終わり方を確かめる。
    ///
    /// # 契約
    /// - 後: `switch` の組の終わり方を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Group]) -> ())]
    pub(super) fn fallen(&mut self, groups: &[Group]) {
        for (at, group) in groups.iter().enumerate() {
            let own = ends(&group.body);
            let place = group.labels.first().map(|label| span(label.1, group.last)).absent(Absent::Empty, group.last);
            if matches!(own, End::Open | End::Loose) {
                self.wrong(place, "X3533", "non-empty case statements must have break or return".to_owned());
            }
            if at.saturating_add(1) < groups.len() && matches!(own, End::Open | End::Mixed) {
                self.wrong(group.last, "X3537", "Fall-throughs in switch statements are not allowed.".to_owned());
            }
        }
    }

    /// `switch` の、選ばれることの決まった1つの組。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: `switch` の、選ばれることの決まった1つの組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Group) -> Result<(), Stuck>)]
    pub(super) fn alone(&mut self, group: &'a Group) -> Result<(), Stuck> {
        let flag = self.flag();
        self.frames.push(Frame::Picked(flag));
        self.flags.push((flag, self.frames.len()));
        self.list(&group.body)?;
        self.flags.pop();
        self.frames.pop();
        self.env.remove(&flag);
        self.woken();
        Ok(())
    }

    /// `switch`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 選ぶ値が決まっていればその組だけ、一つか二つの組なら分かれ道、他は命令の `switch` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &[Group]) -> Result<(), Stuck>)]
    pub(super) fn choose(&mut self, choice: &'a Expr, groups: &'a [Group]) -> Result<(), Stuck> {
        let exact = self.precise.test(choice.place);
        let test = Cell::at(&self.exactly(exact, &mut |own| own.read(choice))?, 0);
        let raw = test;
        let test = match sort_of(&choice.kind) {
            Sort::Bool if self.build.masked(test) => self.build.each(Op::AND, &[&[test], &[Cell::word(1)]]),
            Sort::Bool => self.build.each(Op::MOVC, &[&[test], &[Cell::word(1)], &[Cell::word(0)]]),
            Sort::Real => self.build.each(Op::FTOU, &[&[test]]),
            Sort::Int | Sort::Uint => vec![test],
        };
        let test = Cell::at(&test, 0);
        let looped = self.frames.iter().any(|frame| matches!(frame, Frame::Round { .. } | Frame::Open(..)));
        if let Some(place) = groups.iter().flat_map(|group| &group.body).find_map(skips).filter(|_| looped) {
            return Err(self.wrong(place, "X3708", "continue cannot be used in a switch".to_owned()));
        }
        self.fallen(groups);
        let mut known: Vec<(Option<u32>, Place)> = Vec::new();
        let mut cases: Vec<Vec<Option<u32>>> = Vec::new();
        for group in groups {
            let mut labels = Vec::new();
            for (label, place) in &group.labels {
                let own = match label {
                    Some(label) => {
                        let cells = self.eval(label)?;
                        let cells = self.cast(&cells, sort_of(&label.kind), Sort::Int);
                        Some(cells.first().and_then(|cell| cell.as_word()).ok_or(Stuck::Wrong)?)
                    }
                    None => None,
                };
                if let Some(&(_, first)) = known.iter().find(|one| one.0 == own) {
                    let first = if own.is_some() { first } else { *place };
                    let text = own.map(|own| format!("error, duplicate case {own}")).absent(Absent::Omitted, "error, duplicate default in switch statement".to_owned());
                    return Err(self.wrong(first, "X3532", text));
                }
                known.push((own, *place));
                labels.push(own);
            }
            cases.push(labels);
        }
        if let Some(value) = test.as_word() {
            let found = cases.iter().position(|labels| labels.contains(&Some(value))).or_else(|| cases.iter().position(|labels| labels.contains(&None)));
            return found.and_then(|at| groups.get(at)).map(|group| self.alone(group)).absent(Absent::PastEnd, Ok(()));
        }
        let most = self.build.most(test);
        let ends = |labels: &Vec<Option<u32>>| labels.contains(&None);
        if let ([group], [labels]) = (groups, cases.as_slice()) {
            let inside = !ends(labels) && labels.iter().flatten().any(|&own| most.is_some_and(|most| own <= most));
            if most.is_some() && !inside {
                return Ok(());
            }
            if inside || ends(labels) {
                return self.alone(group);
            }
            if labels.len() > 1 {
                let mut any = Cell::word(0);
                for own in labels.iter().flatten() {
                    let same = self.build.each(Op::IEQ, &[&[test], &[Cell::word(*own)]]);
                    any = Cell::at(&self.build.each(Op::OR, &[&same, &[any]]), 0);
                }
                return self.fork(any, true, Hint::Free, &mut |own| own.alone(group), &mut |_| Ok(()));
            }
        }
        let mut kept: Vec<(&'a Group, Vec<Option<u32>>)> = groups.iter().zip(cases).collect();
        for (_, labels) in &mut kept {
            labels.retain(|own| own.is_none_or(|own| most.is_none_or(|most| own <= most)));
        }
        kept.retain(|own| !own.1.is_empty());
        let count = kept.iter().flat_map(|own| &own.1).flatten().count();
        if most.and_then(|most| usize::try_from(most).ok()).is_some_and(|most| count > most) {
            for own in &mut kept {
                own.1.retain(Option::is_some);
            }
            kept.retain(|own| !own.1.is_empty());
        }
        match kept.as_slice() {
            [] => return Ok(()),
            [(group, labels)] if ends(labels) => return self.alone(group),
            [(group, labels)] if most == Some(1) => {
                let one = labels.contains(&Some(1));
                return self.fork(raw, one, Hint::Free, &mut |own| own.alone(group), &mut |_| Ok(()));
            }
            _ => {}
        }
        let full = most.and_then(|most| usize::try_from(most).ok()).is_some_and(|most| count > most);
        let mut cases: Vec<(Option<&'a Group>, Vec<Option<u32>>)> = kept.into_iter().map(|own| (Some(own.0), own.1)).collect();
        if !full && !cases.iter().any(|own| ends(&own.1)) {
            cases.push((None, vec![None]));
        }
        for (_, labels) in cases.iter_mut().filter(|own| ends(&own.1)) {
            *labels = vec![None];
        }
        let before = self.env.clone();
        self.frames.push(Frame::Switch(Vec::new()));
        let mut made = Vec::new();
        for (group, labels) in cases {
            self.env = before.clone();
            self.path = Path::Alive;
            let outer = self.build.nested();
            if let Some(group) = group {
                self.list(&group.body)?;
            }
            if self.path != Path::Gone {
                self.escape()?;
            }
            made.push((labels, self.build.close(outer)));
        }
        let Some(Frame::Switch(exits)) = self.frames.pop() else { return Err(Stuck::Wrong) };
        let idle = exits.iter().all(|own| own.0 == before) && made.iter().all(|own| empty(&own.1));
        if !idle {
            self.build.steps.push(Step::Switch(test, made));
        }
        self.path = if exits.is_empty() { Path::Gone } else { Path::Alive };
        self.env = if exits.is_empty() { before } else { self.met(&exits) };
        self.resumed();
        Ok(())
    }
}
