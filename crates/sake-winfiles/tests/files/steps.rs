//! 模型の一手と、本物の表との突き合わせ。

use super::*;

/// 開いたファイル `key` の時刻を、表と手本の両方で決める。
pub(super) fn set_times(files: &mut Files, (model, stamped): (&mut BTreeMap<FileKey, Model>, &mut Stamped), key: FileKey, wishes: [Wish; 3], now: u64) {
    let [created, accessed, written] = wishes;
    files.set_times(key, Wishes { created, accessed, written }, now);
    if let Some(file) = model.get_mut(&key) {
        for (pinned, wish) in file.pinned.iter_mut().zip([accessed, written]) {
            *pinned |= wish != Wish::Leave;
        }
        stamped.wish(PATHS.get(file.path).unwrap(), now, wishes);
    }
}

/// 手本で開いたファイル `key` の長さを変えて、伝わる変化を返す。長さを変えるとすぐ伝わり、前に書いた分もここで伝わる。
pub(super) fn resized((model, lengths, stamped): (&mut BTreeMap<FileKey, Model>, &mut BTreeMap<usize, u64>, &mut Stamped), key: FileKey, len: u64, now: u64) -> Option<Written> {
    let file = model.get_mut(&key)?;
    let before = lengths.insert(file.path, len).unwrap();
    let sized = file.grew || before != len;
    (file.wrote, file.grew) = (false, false);
    stamped.wrote(PATHS.get(file.path).unwrap(), now, file.pinned);
    Some(Written { path: path(file.path), sized, archived: false })
}

/// 時刻の操作 `op` を道筋 `at` に、表と手本の両方へ行い、答えを比べる。
pub(super) fn stamp_step(files: &mut Files, stamped: &mut Stamped, tick: &mut impl FnMut(u64) -> u64, at: usize, op: StampOp) -> Result<(), TestCaseError> {
    let parts = *PATHS.get(at).unwrap();
    match op {
        StampOp::Asked(now) => {
            let now = tick(now);
            let stamp = files.stamp(&path(at), now);
            prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.of(parts, now));
        }
        StampOp::Born(now) => {
            let now = tick(now);
            let stamp = files.born(path(at), Entry::File, now);
            prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.born(parts, true, now));
        }
        StampOp::BornDirectory(now) => {
            let now = tick(now);
            let stamp = files.born(path(at), Entry::Directory, now);
            prop_assert_eq!((stamp.created, stamp.accessed, stamp.written, stamp.number), stamped.born(parts, false, now));
        }
        StampOp::Copied { from, over, now } => {
            let now = tick(now);
            files.wrote_copy(&path(from), &path(at), over, now);
            let (_, _, written, _) = stamped.of(PATHS.get(from).unwrap(), now);
            let (created, _, _, number) = if over { stamped.of(parts, now) } else { stamped.born(parts, true, now) };
            stamped.known.insert(parts.to_vec(), (created, now, written, number));
        }
        StampOp::Removed(now) => {
            let now = tick(now);
            files.removed(&path(at), Entry::File, now);
            stamped.removed(parts, true, now);
        }
        StampOp::RemovedDirectory(now) => {
            let now = tick(now);
            files.removed(&path(at), Entry::Directory, now);
            stamped.removed(parts, false, now);
        }
    }
    Ok(())
}

/// 鍵 `key` のハンドルを、表と模型の両方で一つ閉じ、伝える変化を比べる。消えるのを転送が待たせるなら、そう答えることだけを確かめる。
pub(super) fn close_step(files: &mut Files, storage: &mut Closes, (model, vanishing, lengths, closes): (&mut BTreeMap<FileKey, Model>, &mut BTreeSet<usize>, &mut BTreeMap<usize, u64>, &mut Vec<Asked>), key: FileKey) -> Result<(), TestCaseError> {
    let before = model.get(&key).cloned();
    let mut after = (model.clone(), vanishing.clone());
    let gone = close(&mut after.0, &mut after.1, key);
    let busy = gone.is_some_and(|gone| model.values().any(|file| file.path == gone && file.in_flight > 0));
    prop_assert_eq!(files.vanishes_busy(key), busy);
    if busy {
        return Ok(());
    }
    (*model, *vanishing) = after;
    sweep(model, lengths, closes, key);
    // 書いたハンドルを閉じると、書いたことを一度だけ伝える。
    let written = before.filter(|file| file.handles <= 1 && file.wrote).map(|file| Written { path: path(file.path), sized: file.grew, archived: false });
    let removed = erase(closes, gone);
    prop_assert_eq!(files.close(key, storage), Closing { written, removed });
    Ok(())
}

/// 表のファイル・共有・長さが手本と同じ。
pub(super) fn same_tables(files: &Files, model: &BTreeMap<FileKey, Model>, vanishing: &BTreeSet<usize>, lengths: &BTreeMap<usize, u64>, keys: &[FileKey]) -> Result<(), TestCaseError> {
    prop_assert_eq!(files.len(), model.len());
    prop_assert_eq!(files.is_empty(), model.is_empty());
    let held: Vec<_> = files.all_held().map(|held| (held.token, held.path, held.write)).collect();
    prop_assert_eq!(held, model.values().map(|file| (file.token.0, path(file.path), file.opening.access.write)).collect::<Vec<_>>());
    for (dir, parts) in DIRS.iter().enumerate() {
        let below = model.values().any(|file| file.handles > 0 && PATHS.get(file.path).unwrap().starts_with(parts));
        prop_assert_eq!(files.held_below(&named(parts)), below, "{}", dir);
    }
    for at in 0..PATHS.len() {
        prop_assert_eq!(files.in_table(&path(at)), model.values().any(|file| file.path == at));
        prop_assert_eq!(files.held_at(&path(at)), model.values().any(|file| file.handles > 0 && file.path == at));
        prop_assert_eq!(files.vanishing(&path(at).into_path()), vanishing.contains(&at));
    }
    for &key in keys {
        let held = model.get(&key).filter(|file| file.handles > 0);
        let got = files.get(key);
        prop_assert_eq!(got.is_some(), held.is_some());
        if let (Some(got), Some(file)) = (got, held) {
            prop_assert_eq!(got.token(), file.token);
            prop_assert_eq!(got.readable(), file.opening.access.read);
            prop_assert_eq!(got.writable(), file.opening.access.write);
            prop_assert_eq!(got.stampable(), file.opening.access.attributes);
            prop_assert_eq!(got.position(), file.position);
            prop_assert_eq!(got.busy(), file.in_flight > 0);
            prop_assert_eq!(files.length(key), lengths.get(&file.path).copied());
        }
    }
    Ok(())
}

/// 模型の鍵 `key` のハンドルで範囲 `asked` に錠を掛け、掛けたかを返す。排他は何の錠とも重ならず、共有は読める所に掛かる。
pub(super) fn lock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64), exclusive: bool) -> bool {
    let free = model.get(&key).filter(|file| file.handles > 0).is_some_and(|file| {
        if exclusive { met(model, file.path, None, asked).is_empty() } else { !barred(model, file.path, Some(key), asked, Usage::Read) }
    });
    if let Some(file) = model.get_mut(&key).filter(|_| free) {
        file.locks.push((asked, exclusive));
    }
    free
}

/// 模型の鍵 `key` のハンドルの、範囲 `asked` と同じ錠を (排他のものから) 一つ外し、外したかを返す。
pub(super) fn unlock(model: &mut BTreeMap<FileKey, Model>, key: FileKey, asked: (u64, u64)) -> bool {
    let Some(file) = model.get_mut(&key).filter(|file| file.handles > 0) else { return false };
    let same = file.locks.iter().enumerate().filter(|(_, (lock, _))| *lock == asked);
    let found = same.max_by_key(|(at, (_, exclusive))| (*exclusive, std::cmp::Reverse(*at))).map(|(at, _)| at);
    found.map(|at| file.locks.remove(at)).is_some()
}

/// 模型の全てのファイルを鍵の順に閉じる。
pub(super) fn close_all(model: &mut BTreeMap<FileKey, Model>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>) {
    closes.extend(core::mem::take(model).into_values().map(|file| Asked::Closed(file.token)));
    lengths.clear();
}

/// 模型のプロセスが終わる: 全て閉じてから、消えるファイルを道筋の順に消し、消えた道筋を返す。
pub(super) fn exit(model: &mut BTreeMap<FileKey, Model>, vanishing: &mut BTreeSet<usize>, lengths: &mut BTreeMap<usize, u64>, closes: &mut Vec<Asked>) -> Vec<FoldedPath> {
    vanishing.extend(model.values().filter(|file| file.handles > 0 && file.opening.vanishes).map(|file| file.path));
    close_all(model, lengths, closes);
    core::mem::take(vanishing).into_iter().filter_map(|gone| erase(closes, Some(gone))).collect()
}

/// どの道筋とどの鍵についても、いくつかの範囲を錠が拒むかが模型と同じ。
pub(super) fn locks_follow(files: &Files, model: &BTreeMap<FileKey, Model>, keys: &[FileKey]) -> Result<(), TestCaseError> {
    for asked in [(0, 2), (1, 1), (2, 0), (3, 9), (u64::MAX, 1)] {
        let span = Span::new(sake_geom::Span { start: asked.0, len: asked.1 }).unwrap();
        for usage in [Usage::Read, Usage::Write] {
            for at in 0..PATHS.len() {
                prop_assert_eq!(files.locked(&path(at), span, usage), barred(model, at, None, asked, usage));
            }
            for &key in keys {
                let expected = model.get(&key).filter(|file| file.handles > 0).is_some_and(|file| barred(model, file.path, Some(key), asked, usage));
                prop_assert_eq!(files.barred(key, span, usage), expected);
            }
        }
    }
    Ok(())
}

/// 移す先を開いたものが無く、同じ名前でもなければ、記憶域でファイル (`Ok`) かディレクトリ (`Err`) を移したことを表と模型へ伝える。
pub(super) fn moved(files: &mut Files, (model, vanishing, lengths, stamped): (&mut BTreeMap<FileKey, Model>, &mut BTreeSet<usize>, &mut BTreeMap<usize, u64>, &mut Stamped), pair: Result<(usize, usize), (usize, usize)>, over: bool, now: u64) {
    let (from, to) = match pair {
        Ok((from, to)) => (*PATHS.get(from).unwrap(), *PATHS.get(to).unwrap()),
        Err((from, to)) => (*DIRS.get(from).unwrap(), *DIRS.get(to).unwrap()),
    };
    let target = PATHS.iter().position(|other| *other == to);
    if target.is_some_and(|target| model.values().any(|file| file.path == target)) || from == to {
        return;
    }
    files.renamed(&named(from), &named(to), over, now);
    if let Some(target) = target {
        lengths.remove(&target);
    }
    for file in model.values_mut() {
        file.path = rebased(file.path, from, to);
    }
    *vanishing = core::mem::take(vanishing).into_iter().map(|at| rebased(at, from, to)).collect();
    *lengths = core::mem::take(lengths).into_iter().map(|(at, len)| (rebased(at, from, to), len)).collect();
    stamped.moved(from, to, over, now);
}
