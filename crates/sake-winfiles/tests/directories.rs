//! 開いたディレクトリの表 (`sake_winfiles::files::Files` の directory の関数) を、鍵ごとのハンドルの数の模型と比べる。

#[cfg(test)]
mod directories {
    use proptest::prelude::*;
    use sake_host::{FoldedPath, HostPath};
    use sake_ordered::BTreeMap;
    use sake_winfiles::files::{Access, FileKey, Files, Obstacle, Opening, SecurityRights, Share};
    use sake_winfiles::stamps::{Wish, Wishes};

    #[derive(Clone, Debug)]
    enum Op {
        Open(usize, Opening),
        Duplicate(usize),
        Close(usize),
        Written(usize, u64),
    }

    fn opening() -> impl Strategy<Value = Opening> {
        (any::<[bool; 4]>(), any::<[bool; 3]>(), any::<[bool; 3]>()).prop_map(|([read, write, delete, attributes], [r, w, d], [read_control, write_dac, write_owner])| Opening {
            access: Access { read, write, delete, attributes, security: SecurityRights { read_control, write_dac, write_owner } },
            share: Share { read: r, write: w, delete: d },
            vanishes: false,
        })
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            3 => (0usize..2, opening()).prop_map(|(at, opening)| Op::Open(at, opening)),
            1 => (0usize..6).prop_map(Op::Duplicate),
            3 => (0usize..6).prop_map(Op::Close),
            1 => (0usize..6, 1u64..1000).prop_map(|(at, written)| Op::Written(at, written)),
        ]
    }

    fn path(at: usize) -> FoldedPath {
        HostPath::new(vec![sake_text::Wtf8::from(["d", "e"][at])]).folded()
    }

    /// 互いのアクセスを互いの共有が許し合わない (属性だけの開き方は比べない)。
    fn clash(one: Opening, two: Opening) -> bool {
        let touches = |access: Access| access.read || access.write || access.delete;
        let allows = |share: Share, access: Access| (!access.read || share.read) && (!access.write || share.write) && (!access.delete || share.delete);
        touches(one.access) && touches(two.access) && !(allows(one.share, two.access) && allows(two.share, one.access))
    }

    proptest! {
        /// ハンドルの全てを閉じるまで開いていて、その間だけ名前とぶつかる。時刻は開いているハンドルからだけ決まる。
        #[test]
        fn directories_follow_the_model(ops in prop::collection::vec(op(), 0..40), asked in opening()) {
            let mut files = Files::default();
            let mut model: BTreeMap<FileKey, (usize, Opening, u32)> = BTreeMap::new();
            let mut keys = Vec::new();
            let mut written = [0, 1].map(|at| files.stamp(&path(at), 0).written);
            for op in ops {
                match op {
                    Op::Open(at, opening) => {
                        let key = files.open_directory(path(at), opening);
                        prop_assert!(model.insert(key, (at, opening, 1)).is_none(), "鍵は一意");
                        keys.push(key);
                    }
                    Op::Duplicate(at) => if let Some(key) = keys.get(at) {
                        files.duplicated_directory(*key);
                        if let Some((_, _, handles)) = model.get_mut(key) {
                            *handles = handles.saturating_add(1);
                        }
                    },
                    Op::Close(at) => if let Some(key) = keys.get(at) {
                        files.close_directory(*key);
                        if let Some((_, _, handles)) = model.get_mut(key) {
                            *handles = handles.saturating_sub(1);
                        }
                        model.retain(|_, (_, _, handles)| *handles > 0);
                    },
                    Op::Written(at, wanted) => if let Some(key) = keys.get(at) {
                        files.set_directory_times(*key, Wishes { created: Wish::Leave, accessed: Wish::Leave, written: Wish::Set(wanted) }, 5);
                        if let Some((at, _, _)) = model.get(key) {
                            written[*at] = wanted;
                        }
                    },
                }
                for key in &keys {
                    let got = files.directory(*key).map(|directory| (directory.path().clone(), directory.security(), directory.stampable()));
                    prop_assert_eq!(got, model.get(key).map(|(at, opening, _)| (path(*at), opening.access.security, opening.access.attributes)));
                }
                for (at, written) in written.iter().enumerate() {
                    prop_assert_eq!(files.directory_held(&path(at)), model.values().any(|(other, _, _)| *other == at));
                    prop_assert_eq!(files.stamp(&path(at), 9).written, *written);
                    let free = !model.values().any(|(other, opening, _)| *other == at && clash(*opening, asked));
                    prop_assert_eq!(files.name_obstacle(&path(at), asked), (!free).then_some(Obstacle::Sharing));
                }
            }
        }
    }
}
