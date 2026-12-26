//! 一つのファイルの内容を変える全ての道と、記述子の外から写しを持つ見張りを、バイトの並びだけを持つ模型と比べる。

#[cfg(test)]
mod contents {
    use std::ops::Range;

    use proptest::prelude::*;
    use proptest::test_runner::TestCaseError;
    use sake_files::store::InMemory;
    use sake_files::{Access, Answer, Create, Failure, Files, Identity, LastLink, Open, Part, Path, Process, Refusal, Rules, Start, Status, Time, Watched};

    /// 記述子の種類の数。
    const OPENED: usize = 3;
    /// `fallocate` の、長さを変えない旗と穴を空ける旗。
    const KEEP_SIZE: u32 = 1;
    const PUNCH_HOLE: u32 = 2;

    #[derive(Clone, Debug)]
    enum Step {
        Write(usize, Vec<u8>),
        WriteAt(usize, Vec<u8>, i64),
        Resize(usize, i64),
        Allocate(usize, u32, Part),
        PutBack(u64, Vec<u8>),
        Changes,
        Look(u64, usize),
        PeekAt(usize, i64, usize),
        Read(usize, usize),
    }

    fn data() -> impl Strategy<Value = Vec<u8>> {
        prop_oneof![
            3 => prop::collection::vec(any::<u8>(), 0..24),
            1 => (0..3_u8, 4000..4200_usize).prop_map(|(byte, len)| vec![byte; len]),
            1 => (0..9_usize).prop_map(|len| vec![0; len]),
        ]
    }

    fn at() -> impl Strategy<Value = i64> {
        prop_oneof![4 => 0..40_i64, 2 => 4080..4110_i64, 1 => 0..9000_i64]
    }

    fn step() -> impl Strategy<Value = Step> {
        let fd = || 0..OPENED;
        let signed = || prop_oneof![9 => at(), 1 => Just(-1_i64), 1 => Just(-2_i64)];
        let mode = prop_oneof![2 => Just(0), 2 => Just(KEEP_SIZE), 3 => Just(PUNCH_HOLE | KEEP_SIZE), 1 => Just(PUNCH_HOLE), 1 => 0..0x100_u32];
        prop_oneof![
            4 => (fd(), data()).prop_map(|(fd, data)| Step::Write(fd, data)),
            3 => (fd(), data(), signed()).prop_map(|(fd, data, at)| Step::WriteAt(fd, data, at)),
            2 => (fd(), signed()).prop_map(|(fd, size)| Step::Resize(fd, size)),
            4 => (fd(), mode, signed(), signed()).prop_map(|(fd, mode, offset, length)| Step::Allocate(fd, mode, Part { offset, length })),
            4 => (at(), data()).prop_map(|(at, data)| Step::PutBack(at.unsigned_abs(), data)),
            2 => Just(Step::Changes),
            2 => (at(), 0..5000_usize).prop_map(|(at, room)| Step::Look(at.unsigned_abs(), room)),
            2 => (fd(), signed(), 0..40_usize).prop_map(|(fd, at, room)| Step::PeekAt(fd, at, room)),
            2 => (fd(), 0..40_usize).prop_map(|(fd, room)| Step::Read(fd, room)),
        ]
    }

    /// 内容と、その後ろに続く尾を、一つの並びで持つ。尾は、見張る者が最後の頁に書いた、まだファイルの内容でないバイト。
    #[derive(Clone, Debug, Default)]
    struct Model {
        bytes: Vec<u8>,
        size: usize,
        changed: Option<Range<usize>>,
        places: [usize; OPENED],
    }

    impl Model {
        fn note(&mut self, fresh: Range<usize>) {
            if !fresh.is_empty() {
                self.changed = Some(self.changed.take().map_or(fresh.clone(), |before| before.start.min(fresh.start)..before.end.max(fresh.end)));
            }
        }

        fn grow(&mut self, end: usize) {
            self.bytes.resize(self.bytes.len().max(end), 0);
            self.size = self.size.max(end);
        }

        fn write(&mut self, at: usize, data: &[u8]) {
            if data.is_empty() {
                return;
            }
            let end = at.saturating_add(data.len());
            self.note(at.min(self.size)..end);
            self.grow(end);
            self.bytes[at..end].copy_from_slice(data);
        }

        fn resize(&mut self, size: usize) {
            if size != self.size {
                self.note(size.min(self.size)..size.max(self.bytes.len()));
                self.bytes.truncate(self.size);
                self.bytes.resize(size, 0);
                self.size = size;
            }
        }

        fn punch(&mut self, range: Range<usize>) {
            self.note(range.start..range.end.min(self.size));
            let end = range.end.min(self.bytes.len());
            self.bytes[range.start.min(end)..end].fill(0);
        }

        /// 頁の写しを戻す。書いた者の写しなので、変わったとは言わない。
        fn put_back(&mut self, at: usize, data: &[u8]) {
            let (inside, past) = data.split_at(data.len().min(self.size.saturating_sub(at)));
            self.bytes[at..at.saturating_add(inside.len())].copy_from_slice(inside);
            if !past.is_empty() {
                self.bytes.truncate(self.size);
                // 0 だけの尾は、無いのと同じ。
                self.bytes.extend(past.iter().filter(|_| past.iter().any(|byte| *byte != 0)));
            }
        }

        fn shown(&self, at: usize, room: usize, end: usize) -> Vec<u8> {
            self.bytes[..end].iter().skip(at).take(room).copied().collect()
        }

        fn allocate(&mut self, writes: bool, mode: u32, part: Part) -> Result<(), Refusal> {
            let (Ok(offset), Ok(length @ 1..)) = (usize::try_from(part.offset), usize::try_from(part.length)) else { return Err(Refusal::Invalid) };
            allowed(mode)?;
            if !writes {
                return Err(Refusal::BadDescriptor);
            }
            let end = offset.saturating_add(length);
            match mode {
                0 if end > self.size => {
                    self.note(self.size..end);
                    self.grow(end);
                }
                0 | KEEP_SIZE => {}
                3 => self.punch(offset..end),
                _ => return Err(Refusal::NotSupported),
            }
            Ok(())
        }
    }

    /// `fallocate` の旗のうち、開いたものを見る前に断る組 (Linux の vfs_fallocate の順)。
    fn allowed(mode: u32) -> Result<(), Refusal> {
        let [keep, punch, stale, collapse, zero, insert, unshare, far] = std::array::from_fn(|bit| mode >> bit & 1 != 0);
        if stale || far || (punch && (zero || !keep)) {
            return Err(Refusal::NotSupported);
        }
        let others = |own: u32| mode & !own != 0;
        if (collapse && others(8)) || (insert && others(0x20)) || (unshare && others(0x41)) { Err(Refusal::Invalid) } else { Ok(()) }
    }

    const OWNER: Identity = Identity { user: 1000, group: 1000 };
    const START: Start = Start { process: Process(2), identity: OWNER, root: OWNER, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: 0, nanos: 0 } };

    fn told<T>(answer: Result<T, Refusal>) -> Answer<T> {
        answer.map_err(Failure::Refused)
    }

    fn place(at: i64) -> Result<usize, Refusal> {
        usize::try_from(at).map_err(|_| Refusal::Invalid)
    }

    /// 読み書き・追記・読むだけの三つの記述子。
    struct Bench {
        files: Files<InMemory>,
        opened: [i32; OPENED],
        watched: Watched,
        model: Model,
    }

    impl Bench {
        fn new() -> Result<Bench, Failure> {
            let mut files = Files::new(Rules::LINUX, START, InMemory::new(1 << 20));
            let how = |access, status| Open { access, status, create: Create::Missing(0o644), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
            let opened = [
                files.open(Path::here(b"a"), how(Access::ReadWrite, Status::NONE))?,
                files.open(Path::here(b"a"), how(Access::ReadWrite, Status::APPEND))?,
                files.open(Path::here(b"a"), how(Access::Read, Status::NONE))?,
            ];
            let file = files.file(opened[0])?.ok_or(Failure::Broken("ファイルでない"))?;
            let watched = files.watch(file)?;
            Ok(Bench { files, opened, watched, model: Model::default() })
        }

        fn turn(&mut self, step: Step) -> Result<(), TestCaseError> {
            let Bench { files, opened, watched, model } = self;
            match step {
                Step::Write(which, data) => {
                    let got = files.write_part(opened[which], &data, data.len());
                    if which == 2 {
                        prop_assert_eq!(got, told(Err(Refusal::BadDescriptor)));
                        return Ok(());
                    }
                    prop_assert_eq!(got, Ok(()));
                    if !data.is_empty() {
                        let at = if which == 1 { model.size } else { model.places[which] };
                        model.write(at, &data);
                        model.places[which] = at.saturating_add(data.len());
                    }
                }
                Step::WriteAt(which, data, at) => {
                    let got = files.write_at(opened[which], &data, at);
                    let at = place(at).and_then(|at| if which == 2 { Err(Refusal::BadDescriptor) } else { Ok(at) });
                    prop_assert_eq!(got, told(at.map(|_| ())));
                    if let Ok(at) = at {
                        model.write(if which == 1 { model.size } else { at }, &data);
                    }
                }
                Step::Resize(which, size) => {
                    let got = files.resize_open(opened[which], size);
                    let size = place(size).and_then(|size| if which == 2 { Err(Refusal::Invalid) } else { Ok(size) });
                    prop_assert_eq!(got, told(size.map(|_| ())));
                    if let Ok(size) = size {
                        model.resize(size);
                    }
                }
                Step::Allocate(which, mode, part) => prop_assert_eq!(files.allocate(opened[which], mode, part), told(model.allocate(which != 2, mode, part))),
                Step::PutBack(at, data) => {
                    let within = usize::try_from(at).ok().filter(|at| *at <= model.size);
                    let got = files.put_back(watched, at, &data);
                    prop_assert_eq!(got.is_ok(), within.is_some());
                    if let Some(at) = within {
                        model.put_back(at, &data);
                    }
                }
                Step::Changes => {
                    let got = files.changes(watched).map(|range| (range.start, range.end));
                    let expected = model.changed.take().map(|range| (range.start, range.end));
                    prop_assert_eq!(got, expected.map(|(from, to)| (sake_num::len64(from), sake_num::len64(to))));
                }
                Step::Look(at, room) => {
                    let mut out = vec![9; room];
                    let got = files.contents(watched.file(), at, &mut out).map(|count| out[..count].to_vec());
                    let mut expected = model.shown(usize::try_from(at).unwrap_or(usize::MAX), room, model.bytes.len());
                    // 尾の 0 は、あっても無くても同じ頁。
                    let mut got = got.unwrap_or_default();
                    let long = got.len().max(expected.len());
                    prop_assert!(long <= room);
                    got.resize(long, 0);
                    expected.resize(long, 0);
                    prop_assert_eq!(got, expected);
                }
                Step::PeekAt(which, at, room) => {
                    let mut out = vec![9; room];
                    let before = files.position(opened[which]);
                    let got = files.peek_at(opened[which], &mut out, at).map(|count| out[..count].to_vec());
                    prop_assert_eq!(got, told(place(at).map(|at| model.shown(at, room, model.size))));
                    prop_assert_eq!(files.position(opened[which]), before);
                }
                Step::Read(which, room) => {
                    let mut out = vec![9; room];
                    let got = files.read(opened[which], &mut out).map(|count| out[..count].to_vec());
                    let expected = model.shown(model.places[which], room, model.size);
                    model.places[which] = model.places[which].saturating_add(expected.len());
                    prop_assert_eq!(got, Ok(expected));
                }
            }
            prop_assert_eq!(files.length(watched.file()), Ok(sake_num::len64(model.size)));
            prop_assert_eq!(files.audit(), Ok(()));
            Ok(())
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(600))]

        #[test]
        fn every_way_to_change_a_file_reaches_its_watcher(steps in prop::collection::vec(step(), 0..40), unlinks: bool) {
            let bench = Bench::new();
            prop_assert!(bench.is_ok(), "{:?}", bench.err());
            let Ok(mut bench) = bench else { return Ok(()) };
            // 名前が無くなっても、見張る間は内容が残る。
            if unlinks {
                prop_assert_eq!(bench.files.unlink(Path::here(b"a")), Ok(()));
            }
            for step in steps {
                bench.turn(step)?;
            }
            bench.turn(Step::Look(0, 0x8000))?;
            bench.turn(Step::Changes)?;
            let Bench { mut files, opened, watched, model } = bench;
            for fd in opened {
                prop_assert_eq!(files.close(fd), Ok(()));
            }
            let file = watched.file();
            prop_assert_eq!(files.length(file), Ok(sake_num::len64(model.size)));
            prop_assert!(files.watch(file).is_err());
            prop_assert_eq!(files.unwatch(watched), Ok(()));
            prop_assert_eq!(files.length(file), Ok(if unlinks { 0 } else { sake_num::len64(model.size) }));
            prop_assert_eq!(files.watch(file).is_ok(), !unlinks);
            prop_assert_eq!(files.audit(), Ok(()));
        }
    }
}
