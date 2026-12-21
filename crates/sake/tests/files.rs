//! 開いているファイルの表 (`svc::files::Files`) を、鍵から開いたファイルへの写像と道筋ごとの長さの模型と
//! 比べる。開く・位置を変える・要求を始める・終える・閉じる・全て閉じるの任意の並びで、共有の衝突、
//! 位置、長さ、ホストでファイルを閉じる時と順が模型と同じである。

#[cfg(test)]
mod files {
    use std::collections::BTreeMap;

    use kome::{Instant, IoId};
    use proptest::prelude::*;
    use sake::host::{Change, FileToken, Finished, HostPath, Listed, OpenHow, Opened, Ready, Namespace, Transfers, StorageError, Ticket, Transfer};
    use sake::svc::files::{FileKey, Files, Share};

    /// 閉じたファイルを順に覚えるだけの記憶域。
    #[derive(Default)]
    struct Closes(Vec<FileToken>);

    impl Namespace for Closes {
        fn open(&mut self, _: &HostPath, _: OpenHow) -> Result<Opened, StorageError> {
            Err(StorageError::NotFound)
        }
        fn change(&mut self, _: &HostPath, _: Change) -> Result<(), StorageError> {
            Err(StorageError::NotFound)
        }
        fn list(&mut self, _: &HostPath) -> Result<Vec<Listed>, StorageError> {
            Err(StorageError::NotFound)
        }
        fn close(&mut self, file: FileToken) {
            self.0.push(file);
        }
    }

    impl Transfers for Closes {
        fn submit(&mut self, _: Ticket, _: Transfer, _: Instant) {}
        fn cancel(&mut self, _: IoId, _: Instant) {}
        fn poll(&mut self, _: Instant) -> Option<Finished> {
            None
        }
        fn next_ready(&mut self) -> Ready {
            Ready::Idle
        }
        fn await_ready(&mut self, _: Option<Instant>) {}
    
    }

    #[derive(Clone, Debug)]
    struct Model {
        token: FileToken,
        path: usize,
        read: bool,
        write: bool,
        share: Share,
        position: u64,
        held: bool,
        in_flight: u32,
    }

    #[derive(Clone, Debug)]
    enum Op {
        Insert { path: usize, read: bool, write: bool, share: (bool, bool, bool), len: u64 },
        Seek(usize, u64),
        Begin(usize),
        End { at: usize, advance: u64, wrote: bool },
        Close(usize),
        CloseAll,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            4 => (0usize..3, any::<bool>(), any::<bool>(), any::<(bool, bool, bool)>(), 0u64..64)
                .prop_map(|(path, read, write, share, len)| Op::Insert { path, read, write, share, len }),
            2 => (0usize..8, 0u64..128).prop_map(|(at, position)| Op::Seek(at, position)),
            3 => (0usize..8).prop_map(Op::Begin),
            3 => (0usize..8, 0u64..32, any::<bool>()).prop_map(|(at, advance, wrote)| Op::End { at, advance, wrote }),
            3 => (0usize..8).prop_map(Op::Close),
            1 => Just(Op::CloseAll),
        ]
    }

    fn path(index: usize) -> HostPath {
        HostPath::new(vec![sake::text::Wtf8::from(format!("f{index}"))])
    }

    /// `share` が、読み `read` と書き `write` を求めるアクセスを許すか。
    fn allows(share: Share, read: bool, write: bool) -> bool {
        (!read || share.read) && (!write || share.write)
    }

    /// 衝突するのは、ゲストが閉じていない同じ道筋のファイルのどれかと、互いのアクセスを互いの共有が許し合わないとき。
    fn conflicts(model: &BTreeMap<FileKey, Model>, at: usize, read: bool, write: bool, share: Share) -> bool {
        !model.values().filter(|file| file.held && file.path == at).all(|file| allows(file.share, read, write) && allows(share, file.read, file.write))
    }

    /// 閉じられて要求も無ければ、表から外してホストでも閉じる。同じ道筋が他に無ければ長さも忘れる。
    fn sweep(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<FileToken>, key: FileKey) {
        if let Some(file) = model.get(&key).filter(|file| !file.held && file.in_flight == 0).cloned() {
            model.remove(&key);
            closes.push(file.token);
            if !model.values().any(|other| other.path == file.path) {
                lengths.remove(&file.path);
            }
        }
    }

    proptest! {
        #[test]
        fn open_files_follow_the_model(ops in prop::collection::vec(op(), 0..64)) {
            let mut files = Files::default();
            let mut storage = Closes::default();
            let mut model: BTreeMap<FileKey, Model> = BTreeMap::new();
            let mut lengths: BTreeMap<usize, u64> = BTreeMap::new();
            let mut closes = Vec::new();
            let mut keys: Vec<FileKey> = Vec::new();
            let mut token = 0u64;
            for op in ops {
                match op {
                    Op::Insert { path: at, read, write, share: (share_read, share_write, share_delete), len } => {
                        let share = Share { read: share_read, write: share_write, delete: share_delete };
                        prop_assert_eq!(files.conflicts(&path(at), read, write, share), conflicts(&model, at, read, write, share));
                        token = token.wrapping_add(1);
                        let key = files.insert(FileToken(token), path(at), read, write, share, len);
                        prop_assert!(!model.contains_key(&key), "鍵は開いている間一意");
                        model.insert(key, Model { token: FileToken(token), path: at, read, write, share, position: 0, held: true, in_flight: 0 });
                        lengths.insert(at, len);
                        keys.push(key);
                    }
                    Op::Seek(at, position) => if let Some(&key) = keys.get(at) {
                        files.seek(key, position);
                        if let Some(file) = model.get_mut(&key).filter(|file| file.held) {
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
                        files.end(key, advance, wrote, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.in_flight = file.in_flight.saturating_sub(1);
                            file.position = file.position.saturating_add(advance);
                            if wrote && let Some(len) = lengths.get_mut(&file.path) {
                                *len = (*len).max(file.position);
                            }
                            sweep(&mut model, &mut lengths, &mut closes, key);
                        }
                    },
                    Op::Close(at) => if let Some(&key) = keys.get(at) {
                        files.close(key, &mut storage);
                        if let Some(file) = model.get_mut(&key) {
                            file.held = false;
                        }
                        sweep(&mut model, &mut lengths, &mut closes, key);
                    },
                    Op::CloseAll => {
                        files.close_all(&mut storage);
                        closes.extend(core::mem::take(&mut model).into_values().map(|file| file.token));
                    }
                }
                prop_assert_eq!(&storage.0, &closes);
                prop_assert_eq!(files.len(), model.len());
                prop_assert_eq!(files.is_empty(), model.is_empty());
                for at in 0..3 {
                    let shares: Vec<Share> = model.values().filter(|file| file.held && file.path == at).map(|file| file.share).collect();
                    prop_assert_eq!(files.shares(&path(at)), shares);
                }
                for &key in &keys {
                    let held = model.get(&key).filter(|file| file.held);
                    let got = files.get(key);
                    prop_assert_eq!(got.is_some(), held.is_some());
                    if let (Some(got), Some(file)) = (got, held) {
                        prop_assert_eq!(got.token(), file.token);
                        prop_assert_eq!(got.readable(), file.read);
                        prop_assert_eq!(got.writable(), file.write);
                        prop_assert_eq!(got.position(), file.position);
                        prop_assert_eq!(got.busy(), file.in_flight > 0);
                        prop_assert_eq!(files.length(key), lengths.get(&file.path).copied());
                    }
                }
            }
        }

        #[test]
        fn advancing_saturates(start in any::<u64>(), by in any::<u64>()) {
            let mut files = Files::default();
            let key = files.insert(FileToken(1), path(0), true, false, Share { read: true, write: true, delete: false }, 0);
            files.seek(key, start);
            let mut storage = Closes::default();
            files.begin(key);
            files.end(key, by, false, &mut storage);
            prop_assert_eq!(files.get(key).map(sake::svc::files::OpenFile::position), Some(start.saturating_add(by)));
        }
    }
}
