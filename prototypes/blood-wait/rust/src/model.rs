//! model_tests.blood の模型と同じものを、手書きの幅優先探索で調べる。

use std::collections::{HashSet, VecDeque};

use crate::{Mode, Object, Owner, Pending, Step, World};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Table {
    world: World,
    at: Vec<u32>,
    blocked: Vec<Option<Pending>>,
    dead: Vec<bool>,
}

#[derive(Clone, Copy)]
pub struct Philosophers {
    pub n: usize,
    pub all_at_once: bool,
    pub mortal: bool,
}

#[derive(Debug)]
pub enum Verdict {
    Proved { states: usize, edges: usize },
    Deadlock,
    Broken(&'static str),
}

impl Philosophers {
    fn length(self) -> u32 {
        if self.all_at_once { 3 } else { 4 }
    }

    fn forks(self, who: usize) -> [u32; 2] {
        [(who % self.n + 1) as u32 * 4, ((who + 1) % self.n + 1) as u32 * 4]
    }

    fn inside(self, t: &Table, who: usize) -> bool {
        !t.dead[who] && t.blocked[who].is_none() && t.at[who] == self.length() - 2
    }

    fn start(self) -> Table {
        let mut world = World::default();
        for _ in 0..self.n {
            world.mutex(None);
        }
        Table { world, at: vec![0; self.n], blocked: vec![None; self.n], dead: vec![false; self.n] }
    }

    fn run(self, t: &mut Table, who: usize) -> bool {
        let me = who as u32 + 1;
        if let Some(p) = &t.blocked[who] {
            if !matches!(t.world.attempt(p), Ok(Some(_))) {
                return false;
            }
            t.blocked[who] = None;
            t.at[who] += 1;
            return true;
        }
        let forks = self.forks(who);
        let pc = t.at[who];
        if pc < self.length() - 2 {
            let step = if self.all_at_once { t.world.wait_many(me, &forks, true, u32::MAX, false) } else { t.world.wait_one(me, forks[pc as usize], u32::MAX, false) };
            match step {
                Ok(Step::Done(_)) => t.at[who] = pc + 1,
                Ok(Step::Blocked(p)) => t.blocked[who] = Some(p),
                Err(_) => return false,
            }
            return true;
        }
        let released = t.world.release_mutex(forks[(pc - (self.length() - 2)) as usize], me);
        t.at[who] = pc + 1;
        released.is_ok()
    }

    fn successors(self, s: &Table) -> Vec<Table> {
        let mut out = Vec::new();
        let mut finished = true;
        for who in 0..self.n {
            if s.dead[who] || s.at[who] == self.length() {
                continue;
            }
            finished = false;
            if self.mortal {
                let mut t = s.clone();
                t.world.exit(who as u32 + 1, None);
                t.dead[who] = true;
                t.blocked[who] = None;
                out.push(t);
            }
            let mut t = s.clone();
            if self.run(&mut t, who) {
                out.push(t);
            }
        }
        if finished {
            out.push(s.clone());
        }
        out
    }

    fn broken(self, s: &Table) -> Option<&'static str> {
        for who in 0..self.n {
            if self.inside(s, who) && self.inside(s, (who + 1) % self.n) {
                return Some("mutual_exclusion");
            }
            if let Some(p) = &s.blocked[who]
                && p.mode == Mode::All
                && p.targets.as_slice().iter().flatten().any(|&o| matches!(s.world.objects[o], Object::Mutex { owner: Owner::Held { thread, .. } } if thread == p.me))
            {
                return Some("wait_all_atomic");
            }
        }
        None
    }

    #[must_use]
    pub fn explore(self) -> Verdict {
        let start = self.start();
        let mut seen = HashSet::from([start.clone()]);
        let mut queue = VecDeque::from([start]);
        let mut edges = 0;
        while let Some(s) = queue.pop_front() {
            if let Some(what) = self.broken(&s) {
                return Verdict::Broken(what);
            }
            let next = self.successors(&s);
            if next.is_empty() {
                return Verdict::Deadlock;
            }
            edges += next.len();
            for t in next {
                if !seen.contains(&t) {
                    seen.insert(t.clone());
                    queue.push_back(t);
                }
            }
        }
        Verdict::Proved { states: seen.len(), edges }
    }
}
