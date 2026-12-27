//! 開いているファイルの表 (`svc::files::Files`) を、鍵から開いたファイルへの写像と道筋ごとの長さの模型と
//! 比べる。開く・位置を変える・要求を始める・終える・長さを変える・閉じる・全て閉じるの任意の並びで、伝える変化、共有の衝突、
//! 位置、長さ、ホストでファイルを閉じる時と順が模型と同じである。

#[cfg(test)]
#[path = "common/stamped.rs"]
mod stamped;

#[cfg(test)]
mod files {
    mod shared;
    use self::shared::*;
    mod model;
    use self::model::*;
    mod steps;
    use self::steps::*;

    use sake_ordered::{BTreeMap, BTreeSet};

    use kome::{Instant, IoId};
    use proptest::prelude::*;
    use sake_host::{FileIdentity, Change, FileToken, Finished, FoldedPath, HostPath, Listed, OpenHow, Opened, Ready, Relocation, Namespace, Transfers, StorageError, Ticket, Transfer};
    use sake_winfiles::files::{SecurityRights, Access, Closing, FileKey, Files, Hold, Obstacle, Opening, Share, Span, Usage, Written};
    use sake_winfiles::attributes::{Attributes, Marks};
    use sake_winfiles::stamps::{Entry, Wish, Wishes};

    use super::stamped::Stamped;

    proptest! {
        #[test]
        fn open_files_follow_the_model(ops in prop::collection::vec(op(), 0..64)) {
            let mut files = Files::default();
            let mut stamped = Stamped::default();
            let mut storage = Closes::default();
            let mut model: BTreeMap<FileKey, Model> = BTreeMap::new();
            let mut lengths: BTreeMap<usize, u64> = BTreeMap::new();
            let mut vanishing: BTreeSet<usize> = BTreeSet::new();
            let mut closes = Vec::new();
            let mut keys: Vec<FileKey> = Vec::new();
            let mut token = 0u64;
            let mut time = 0u64;
            let mut tick = |passed: u64| {
                time = time.saturating_add(passed);
                time
            };
            for op in ops {
                match op {
                    Op::Insert { path: at, opening, len } => {
                        prop_assert_eq!(files.obstacle(&path(at), opening, &mut storage), obstacle(&model, &vanishing, at, opening));
                        // リンクが無ければ、名前は中身と同じ訳で消せない。
                        prop_assert_eq!(files.name_obstacle(&path(at), opening), obstacle(&model, &vanishing, at, opening));
                        token = token.wrapping_add(1);
                        let key = files.insert(FileToken(token), path(at), opening, len);
                        prop_assert!(!model.contains_key(&key), "鍵は開いている間一意");
                        model.insert(key, Model { token: FileToken(token), path: at, opening, position: 0, handles: 1, in_flight: 0, wrote: false, grew: false, pinned: [false; 2], locks: Vec::new() });
                        lengths.insert(at, len);
                        keys.push(key);
                    }
                    Op::Seek(at, position) => if let Some(&key) = keys.get(at) {
                        files.seek(key, position);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) {
                            file.position = position;
                        }
                    },
                    Op::Begin(at) => if let Some(&key) = keys.get(at) {
                        files.begin(key);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_add(1);
                        }
                    },
                    Op::End { at, advance, wrote } => if let Some(&key) = keys.get(at) {
                        let wrote = wrote.map(&mut tick);
                        files.end(key, advance, wrote, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(advance);
                            if let Some(now) = wrote.filter(|_| advance > 0) {
                                file.wrote = true;
                                let len = lengths.get_mut(&file.path).unwrap();
                                file.grew |= file.position > *len;
                                *len = (*len).max(file.position);
                                stamped.wrote(PATHS.get(file.path).unwrap(), now, file.pinned);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::FinishReading(at, read) => if let Some(&key) = keys.get(at) && model.get(&key).is_some_and(|file| !file.wrote && !file.opening.vanishes && !vanishing.contains(&file.path)) {
                        files.finish_reading(key, read, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(read);
                            file.handles = 0;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        close_step(&mut files, &mut storage, (&mut model, &mut vanishing, &mut lengths, &mut closes), key)?;
                    },
                    Op::Duplicate(at) => if let Some(&key) = keys.get(at) {
                        files.duplicated(key);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) {
                            file.handles = file.handles.saturating_add(1);
                        }
                    },
                    Op::Exit => {
                        let removed = files.exit(&mut storage);
                        let gone = exit(&mut model, &mut vanishing, &mut lengths, &mut closes);
                        prop_assert_eq!(removed, gone);
                    }
                    Op::CloseAll => {
                        files.close_all(&mut storage);
                        close_all(&mut model, &mut lengths, &mut closes);
                        vanishing.clear();
                    }
                    Op::Moved { pair, over, now } => {
                        let now = tick(now);
                        moved(&mut files, (&mut model, &mut vanishing, &mut lengths, &mut stamped), pair, over, now);
                    }
                    Op::Resize(at, len, now) => if let Some(&key) = keys.get(at) {
                        let now = tick(now);
                        prop_assert_eq!(files.resize(key, sake_winfiles::files::Length { len, now }), resized((&mut model, &mut lengths, &mut stamped), key, len, now));
                    },
                    Op::SetTimes(at, wishes, now) => if let Some(&key) = keys.get(at) {
                        set_times(&mut files, (&mut model, &mut stamped), key, wishes, tick(now));
                    },
                    Op::Stamp(at, op) => stamp_step(&mut files, &mut stamped, &mut tick, at, op)?,
                    Op::Replaced(at, len) => {
                        files.replaced(&path(at), len);
                        if let Some(known) = lengths.get_mut(&at) {
                            *known = len;
                        }
                    }
                    Op::Lock(at, asked, exclusive) => if let Some(&key) = keys.get(at) {
                        let hold = if exclusive { Hold::Exclusive } else { Hold::Shared };
                        prop_assert_eq!(files.lock(key, Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap(), hold), lock(&mut model, key, asked, exclusive));
                    },
                    Op::Unlock(at, asked) => if let Some(&key) = keys.get(at) {
                        prop_assert_eq!(files.unlock(key, Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap()), unlock(&mut model, key, asked));
                    },
                }
                prop_assert_eq!(&storage.0, &closes);
                same_tables(&files, &model, &vanishing, &lengths, &keys)?;
                locks_follow(&files, &model, &keys)?;
            }
        }

        #[test]
        fn closing_everything_drops_the_locks(start in any::<u64>(), len in any::<u64>()) {
            let mut files = Files::default();
            let opening = Opening { access: Access { read: true, ..Access::WRITE }, share: Share { read: true, write: true, delete: false }, vanishes: false };
            let key = files.insert(FileToken(1), path(0), opening, 0);
            if let Some(span) = Span::new(sake_geom::Span { start, len }) {
                prop_assert!(files.lock(key, span, Hold::Exclusive));
                files.close_all(&mut Closes::default());
                prop_assert!(!files.unlock(key, span));
                let again = files.insert(FileToken(2), path(0), opening, 0);
                prop_assert!(files.lock(again, span, Hold::Exclusive));
            }
        }

        #[test]
        fn advancing_saturates(start in any::<u64>(), by in any::<u64>()) {
            let mut files = Files::default();
            let key = files.insert(FileToken(1), path(0), Opening { access: Access::READ, share: Share::ALL, vanishes: false }, 0);
            files.seek(key, start);
            let mut storage = Closes::default();
            files.begin(key);
            files.end(key, by, None, &mut storage);
            prop_assert_eq!(files.get(key).map(sake_winfiles::files::OpenFile::position), Some(start.saturating_add(by)));
        }

        /// ファイルの時刻は、初めの一度だけ壁時計を読み、その後は実行の時刻の進みを 100 ナノ秒の単位で足す。
        #[test]
        fn the_file_clock_reads_the_wall_once(wall in 0..1u64 << 62, times in prop::collection::vec(0..1u64 << 60, 1..8)) {
            let mut files = Files::default();
            let mut reads = 0u32;
            let first = times[0] / 100;
            for time in &times {
                let shown = files.clock(Instant::from_nanos(*time), || {
                    reads = reads.saturating_add(1);
                    wall
                });
                prop_assert_eq!(shown, wall.wrapping_sub(first).wrapping_add(time / 100));
            }
            prop_assert_eq!(reads, 1);
        }
    }

    proptest! {
        /// リンクした二つの名前への操作は、一つの名前への同じ操作と同じ中身の状態になる。片方の名前を消しても残りに状態が残る。
        #[test]
        fn linked_names_share_one_content(ops in prop::collection::vec(shared(), 0..32), dropped in any::<bool>()) {
            let (one, two) = (named(&["a"]), named(&["b"]));
            let mut files = Files::default();
            let mut alone = Files::default();
            alone.stamp(&one, 0);
            files.link(&one, two.clone(), sake_winfiles::files::Length { len: 0, now: 0 });
            let (mut keys, mut lone_keys) = (Vec::new(), Vec::new());
            for op in &ops {
                shared_step(&mut files, &mut keys, (&one, &two), op);
                shared_step(&mut alone, &mut lone_keys, (&one, &one), op);
                for name in [&one, &two] {
                    same_content(&mut files, name, &mut alone, &one)?;
                }
            }
            let (gone, kept) = if dropped { (&two, &one) } else { (&one, &two) };
            files.removed(gone, Entry::File, 100);
            // 消した名前は、記憶域にも無いと答える。
            let mut storage = Closes(vec![Asked::Removed(gone.clone().into_path())]);
            prop_assert_eq!(files.marks(kept, &mut storage), alone.marks(&one, &mut storage));
            prop_assert_eq!(files.stamp(kept, 100).written, alone.stamp(&one, 100).written);
            prop_assert_eq!(files.marks(gone, &mut storage), None);
            // 残りの名前も消せば、同じ名前で作り直したファイルに状態は残らない。
            files.removed(kept, Entry::File, 100);
            prop_assert_eq!(files.marks(kept, &mut storage), None);
        }

        /// 一覧に出る情報は、その名前で触れたときのもののまま。他の名前で変えても動かない。開いている間は今の情報を出すので無い。
        #[test]
        fn a_listing_shows_what_its_own_name_touched(ops in prop::collection::vec((any::<bool>(), 1u32..8), 0..16)) {
            let names = [named(&["a"]), named(&["b"])];
            let mut files = Files::default();
            let mut storage = Closes::default();
            prop_assert!(files.listed(&names[0]).is_none());
            for name in &names {
                files.linked_file(name, 6, &mut storage);
            }
            let mut last = [None, None];
            for (other, bits) in ops {
                let at = usize::from(other);
                let marks = Marks::File(Attributes::set(bits));
                files.mark(names[at].clone(), marks);
                last[at] = Some(marks);
                for (name, last) in names.iter().zip(last) {
                    let listed = files.listed(name).unwrap();
                    prop_assert_eq!((listed.marks, listed.len), (last, 6));
                }
            }
            let key = files.insert(FileToken(1), names[0].clone(), Opening { access: Access::READ, share: Share::ALL, vanishes: false }, 6);
            prop_assert!(files.listed(&names[0]).is_none());
            drop(files.close(key, &mut storage));
            prop_assert!(files.listed(&names[0]).is_some());
        }
    }

    /// 前の実行で作られたリンクは、片方の名前に状態ができた後で他の名前を開くか聞くと、同じ中身の組になる。
    #[test]
    fn a_link_made_before_the_run_is_found() {
        let (one, two, other) = (named(&["a"]), named(&["b"]), named(&["d", "a"]));
        let mut files = Files::default();
        let mut storage = Closes::default();
        // 組が無ければ記憶域に尋ねず、別の中身のままになる。
        assert_eq!(files.marks(&two, &mut storage), None);
        files.linked_file(&one, 6, &mut storage);
        let marks = Marks::File(Attributes::set(1));
        files.mark(one.clone(), marks);
        assert_eq!(files.marks(&two, &mut storage), Some(marks));
        assert_eq!(files.marks(&other, &mut storage), None);
        let exclusive = Opening { access: Access::READ, share: Share { read: false, write: false, delete: false }, vanishes: false };
        files.insert(FileToken(1), one.clone(), exclusive, 6);
        assert_eq!(files.obstacle(&two, exclusive, &mut storage), Some(Obstacle::Sharing));
        assert_eq!(files.name_obstacle(&two, exclusive), None);
    }
}
