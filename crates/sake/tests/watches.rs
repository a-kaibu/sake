//! 通知の表の性質。どの操作がどの種類の変化を起こすかの照合は guest/chgkinds.c。

#[cfg(test)]
#[path = "common/kernel.rs"]
mod kernel;

#[cfg(test)]
mod watches {
    use super::kernel::a_thread_and;
    use sake::host::{FoldedPath, HostPath};
    use sake::svc::watches::{Asked, Kinds, Raised, Watches};
    use sake::text::Wtf8;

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
}
