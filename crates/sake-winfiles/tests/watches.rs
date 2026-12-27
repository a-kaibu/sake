//! 通知の表の性質。どの操作がどの種類の変化を起こすかの照合は guest/chgkinds.c。

#[cfg(test)]
#[path = "../../sake/tests/common/kernel.rs"]
mod kernel;

#[cfg(test)]
mod watches {
    use super::kernel::a_thread_and;
    use proptest::prelude::*;
    use sake_host::{FoldedPath, HostPath};
    use sake_winfiles::watches::{Asked, Kinds, Raised, WatchKey, Watches};
    use sake_text::Wtf8;

    fn path(parts: &[&str]) -> FoldedPath {
        HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect()).folded()
    }

    /// 測った順 (guest/chgkinds.golden) に、直ぐ下だけの通知と下も見る通知が合図され、合図の後の変化が溜まり、移したディレクトリを
    /// 追い、消えたディレクトリの通知は種類に依らず合図されて、もう要求を受けない。
    #[test]
    fn watches_follow_the_measured_requests() {
        let (kernel, thread, [flat, deep]) = a_thread_and();
        let owner = kernel.process_of(thread).unwrap();
        let [flat, deep] = [flat, deep].map(|signal| Raised { owner, signal });
        let mut watches = Watches::default();
        assert!(watches.is_empty());
        let dir = path(&["Dir"]);
        let near = watches.insert(dir.clone(), false, Kinds::FILE_NAME, flat);
        let far = watches.insert(dir.clone(), true, Kinds::FILE_NAME.with(Kinds::SIZE), deep);
        assert!(near != far && !watches.is_empty());

        // 見張るディレクトリ自身、隣、待っていない種類の変化は伝わらない。
        assert_eq!(watches.note(&dir, Kinds::ALL), []);
        assert_eq!(watches.note(&path(&["dirs", "a"]), Kinds::ALL), []);
        assert_eq!(watches.note(&path(&["dir", "a"]), Kinds::LAST_WRITE), []);
        assert_eq!(watches.note(&path(&["dir", "a"]), Kinds::NONE), []);

        // 下のディレクトリの中の変化は、下も見る通知だけに伝わる。
        assert_eq!(watches.note(&path(&["DIR", "sub", "a"]), Kinds::FILE_NAME), [deep]);
        assert_eq!(watches.note(&path(&["DIR", "a"]), Kinds::FILE_NAME), [flat]);
        // 下も見る通知は要求が無かったので溜めていて、次の要求がすぐ終わり、その次は待つ。
        assert_eq!(watches.ask(far), Some(Asked::Ready));
        assert_eq!(watches.ask(far), Some(Asked::Waiting));
        assert_eq!(watches.ask(near), Some(Asked::Waiting));

        // 名前を変えたディレクトリを、新しい名前で見張り続ける。
        watches.renamed(&dir, &path(&["up", "new"]));
        assert_eq!(watches.note(&path(&["dir", "a"]), Kinds::FILE_NAME), []);
        assert_eq!(watches.note(&path(&["up", "new", "a"]), Kinds::FILE_NAME), [flat, deep]);

        // 消えたディレクトリの通知は、要求が無くても合図される。
        assert_eq!(watches.vanished(&path(&["up"])), []);
        assert_eq!(watches.vanished(&path(&["up", "new"])), [flat, deep]);
        assert_eq!(watches.vanished(&path(&["up", "new"])), []);
        assert_eq!((watches.ask(near), watches.ask(far)), (Some(Asked::Gone), Some(Asked::Gone)));
        assert_eq!(watches.note(&path(&["up", "new", "a"]), Kinds::ALL), []);

        watches.remove(near);
        assert_eq!(watches.ask(near), None);
        watches.remove(far);
        assert!(watches.is_empty());
    }
    /// 終わったプロセスの通知だけが消え、他のプロセスの通知は変化を受け続ける。
    #[test]
    fn watches_of_an_ended_process_are_forgotten() {
        let (mut kernel, thread, [parent, child]) = a_thread_and();
        let parent = Raised { owner: kernel.process_of(thread).unwrap(), signal: parent };
        let (ended, _) = kernel.create_process(kome::AddrWidth::Bits32, kome::PageSize::new(4096).unwrap()).unwrap();
        let child = Raised { owner: ended, signal: child };
        let mut watches = Watches::default();
        let dir = path(&["dir"]);
        let kept = watches.insert(dir.clone(), false, Kinds::FILE_NAME, parent);
        let gone = watches.insert(dir, false, Kinds::FILE_NAME, child);
        let file = path(&["dir", "a"]);
        assert_eq!(watches.note(&file, Kinds::FILE_NAME), [parent, child]);
        watches.forget(ended);
        assert_eq!(watches.ask(gone), None);
        assert_eq!(watches.ask(kept), Some(Asked::Waiting));
        assert_eq!(watches.note(&file, Kinds::FILE_NAME), [parent]);
    }

    /// 模型の一つの通知。
    #[derive(Clone, Debug)]
    struct Model {
        key: WatchKey,
        dir: Option<Vec<&'static str>>,
        subtree: bool,
        filter: Kinds,
        /// 終わっていない要求の数と、要求の無いあいだの変化。
        waiting: u32,
        missed: bool,
        raised: Raised,
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert { dir: usize, subtree: bool, size: bool, second: bool },
        Ask(usize),
        Note { dir: usize, below: bool, size: bool },
        Vanished(usize),
        Renamed(usize, usize),
        Forget(bool),
    }

    const DIRS: [&[&str]; 4] = [&["d"], &["d", "s"], &["e"], &["e", "s"]];

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (0usize..DIRS.len(), any::<[bool; 3]>()).prop_map(|(dir, [subtree, size, second])| Op::Insert { dir, subtree, size, second }),
            3 => (0usize..6).prop_map(Op::Ask),
            6 => (0usize..DIRS.len(), any::<[bool; 2]>()).prop_map(|(dir, [below, size])| Op::Note { dir, below, size }),
            1 => (0usize..DIRS.len()).prop_map(Op::Vanished),
            1 => (0usize..DIRS.len(), 0usize..DIRS.len()).prop_map(|(from, to)| Op::Renamed(from, to)),
            1 => any::<bool>().prop_map(Op::Forget),
        ]
    }

    const fn kinds(size: bool) -> Kinds {
        if size { Kinds::SIZE } else { Kinds::FILE_NAME }
    }

    proptest! {
        /// どの操作の並びでも、合図する通知と要求の答えが、要求を数える模型と同じ。
        #[test]
        fn watches_follow_the_model(ops in prop::collection::vec(op(), 0..48)) {
            let (mut kernel, thread, signals) = a_thread_and();
            let [one, two] = signals;
            let first = Raised { owner: kernel.process_of(thread).unwrap(), signal: one };
            let (other, _) = kernel.create_process(kome::AddrWidth::Bits32, kome::PageSize::new(4096).unwrap()).unwrap();
            let second = Raised { owner: other, signal: two };
            let mut watches = Watches::default();
            let mut model: Vec<Model> = Vec::new();
            let mut keys = Vec::new();
            for op in ops {
                match op {
                    Op::Insert { dir, subtree, size, second: by_second } => {
                        let raised = if by_second { second } else { first };
                        let key = watches.insert(path(DIRS[dir]), subtree, kinds(size), raised);
                        model.push(Model { key, dir: Some(DIRS[dir].to_vec()), subtree, filter: kinds(size), waiting: 1, missed: false, raised });
                        keys.push(key);
                    }
                    Op::Ask(at) => if let Some(key) = keys.get(at) {
                        let want = model.iter_mut().find(|watch| watch.key == *key).map(|watch| match (&watch.dir, watch.missed) {
                            (None, _) => Asked::Gone,
                            (Some(_), true) => {
                                watch.missed = false;
                                Asked::Ready
                            }
                            (Some(_), false) => {
                                watch.waiting = watch.waiting.saturating_add(1);
                                Asked::Waiting
                            }
                        });
                        prop_assert_eq!(watches.ask(*key), want);
                    },
                    Op::Note { dir, below, size } => {
                        let mut parts = DIRS[dir].to_vec();
                        if below {
                            parts.push("x");
                        }
                        let changed: Vec<&str> = parts.iter().copied().chain(["f"]).collect();
                        let mut want = Vec::new();
                        for watch in &mut model {
                            let Some(dir) = &watch.dir else { continue };
                            if watch.filter == kinds(size) && (*dir == parts || (watch.subtree && parts.starts_with(dir))) {
                                if watch.waiting > 0 {
                                    watch.waiting = watch.waiting.saturating_sub(1);
                                    want.push(watch.raised);
                                } else {
                                    watch.missed = true;
                                }
                            }
                        }
                        prop_assert_eq!(watches.note(&path(&changed), kinds(size)), want);
                    }
                    Op::Vanished(dir) => {
                        let mut want = Vec::new();
                        for watch in &mut model {
                            if watch.dir.as_deref() == Some(DIRS[dir]) {
                                watch.dir = None;
                                want.push(watch.raised);
                            }
                        }
                        prop_assert_eq!(watches.vanished(&path(DIRS[dir])), want);
                    }
                    Op::Renamed(from, to) => {
                        watches.renamed(&path(DIRS[from]), &path(DIRS[to]));
                        for watch in &mut model {
                            if let Some(rest) = watch.dir.as_deref().and_then(|dir| dir.strip_prefix(DIRS[from])) {
                                watch.dir = Some(DIRS[to].iter().chain(rest).copied().collect());
                            }
                        }
                    }
                    Op::Forget(by_second) => {
                        let owner = if by_second { second.owner } else { first.owner };
                        watches.forget(owner);
                        model.retain(|watch| watch.raised.owner != owner);
                    }
                }
                prop_assert_eq!(watches.is_empty(), model.is_empty());
            }
        }
    }
}
