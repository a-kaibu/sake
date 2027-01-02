//! 制御できるホスト (sake-host-fake の `FakeHost`) を、ファイルの表・出力・音・画面・入力・時計の模型と比べる。
//! 記憶域は名前を Windows 実機の大文字の表 (`sake::host::fold_name`) で大文字と小文字を区別せずに探し、開き方の規則は実ホストと同じ。出力・音・画面は
//! 受けた順に残り、入力は届く時刻の順 (同じ時刻なら足した順) に渡し、時計は命令の数と眠りで進む。

#[path = "common/storage.rs"]
mod storage;

#[cfg(test)]
mod fake_host {
    use sake_ordered::BTreeMap;

    use kome::{Duration, Instant, InstanceId};
    use proptest::prelude::*;
    use super::storage::creates;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::host::{Browser, Page, PagePlace, PageView, Clock, Work, Console, Ready, Control, Create, FileToken, Frame, HostPath, Input, InputEvent, OpenHow, Output, Screen, Sound, SoundFormat, SoundSample, SoundStream, Speaker, Namespace, Transfers, StorageError, Stream};

    /// 置く名前 (大文字と小文字を変えて使う)。`d/b` があるので `d` はディレクトリ。
    const NAMES: [&str; 4] = ["a", "d/b", "c", "x/y"];

    #[derive(Clone, Debug)]
    enum Op {
        Add { name: usize, upper: bool, contents: Vec<u8> },
        Open { name: usize, upper: bool, create: Create, truncate: bool },
        Close(usize),
        Write { err: bool, bytes: Vec<u8> },
        SoundOpen { stream: u32, rate: u32 },
        Play { stream: u32, bytes: Vec<u8> },
        Pull { stream: u32, len: usize },
        Frame { window: u32 },
        Page { view: u32, change: u8, bytes: Vec<u8> },
        AddInput { at: u64, x: i32 },
        TakeInput,
        Sleep(u64),
        Ran(u64),
        Cost(u64),
        Begin,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0usize..4, any::<bool>(), prop::collection::vec(any::<u8>(), 0..6)).prop_map(|(name, upper, contents)| Op::Add { name, upper, contents }),
            (0usize..5, any::<bool>(), creates(), any::<bool>()).prop_map(|(name, upper, create, truncate)| Op::Open { name, upper, create, truncate }),
            (0usize..6).prop_map(Op::Close),
            (any::<bool>(), prop::collection::vec(any::<u8>(), 0..6)).prop_map(|(err, bytes)| Op::Write { err, bytes }),
            (0u32..3, 1u32..8).prop_map(|(stream, rate)| Op::SoundOpen { stream, rate }),
            (0u32..3, prop::collection::vec(any::<u8>(), 0..40)).prop_map(|(stream, bytes)| Op::Play { stream, bytes }),
            (0u32..3, 0usize..40).prop_map(|(stream, len)| Op::Pull { stream, len }),
            (0u32..4).prop_map(|window| Op::Frame { window }),
            (0u32..4, 0u8..4, prop::collection::vec(any::<u8>(), 0..6)).prop_map(|(view, change, bytes)| Op::Page { view, change, bytes }),
            (0u64..50, any::<i32>()).prop_map(|(at, x)| Op::AddInput { at, x }),
            Just(Op::TakeInput),
            (0u64..60).prop_map(Op::Sleep),
            (0u64..20).prop_map(Op::Ran),
            (0u64..4).prop_map(Op::Cost),
            Just(Op::Begin),
        ]
    }

    /// HTML の部品の変化の `change` 番目の種類。
    fn page_change(view: PageView, change: u8, html: Vec<u8>, at: Instant) -> Page {
        let place = PagePlace { left: -1, top: 2, width: 3, height: 4, shown: change == 0 };
        match change {
            0 => Page::Open { view, place },
            1 => Page::Place { view, place },
            2 => Page::Load { view, at, html },
            _ => Page::Close { view },
        }
    }

    /// 名前 `index` の道筋 (4 は根)。`upper` なら大文字で。
    fn path(index: usize, upper: bool) -> (String, HostPath) {
        let name = NAMES.get(index).copied().unwrap_or("");
        let shown = if upper { name.to_ascii_uppercase() } else { name.to_owned() };
        (name.to_owned(), HostPath::new(shown.split('/').filter(|part| !part.is_empty()).map(sake::text::Wtf8::from).collect()))
    }

    /// 模型で `name` がディレクトリか (根、またはどれかのファイルの途中にある)。
    fn directory(files: &BTreeMap<String, Vec<u8>>, name: &str) -> bool {
        name.is_empty() || files.keys().any(|file| file.strip_prefix(name).is_some_and(|rest| rest.starts_with('/')))
    }

    /// 模型: 置いたファイル、開いたファイル、出力、音と流れの列、画面、入力 (届く時刻・足した順)、時計。
    #[derive(Default)]
    struct Model {
        files: BTreeMap<String, Vec<u8>>,
        open: Vec<(FileToken, String)>,
        out: Vec<u8>,
        err: Vec<u8>,
        /// 音と画面 (受けた順に混ぜて)。
        outputs: Vec<Output>,
        rings: BTreeMap<u32, (usize, Vec<u8>)>,
        inputs: Vec<(u64, usize, InputEvent)>,
        now: u64,
        ran: u64,
        cost: u64,
        added: usize,
        runs: Vec<InstanceId>,
        halt: Option<u64>,
    }

    impl Model {
        /// 偽のホストと模型の両方に `op` を行い、答えを比べる。
        fn step(&mut self, host: &mut FakeHost, op: Op) -> Result<(), TestCaseError> {
            match op {
                Op::Add { name, upper, contents } => {
                    let (key, _) = path(name, false);
                    let shown = if upper { key.to_ascii_uppercase() } else { key.clone() };
                    host.add_file(&shown, &contents);
                    self.files.insert(key, contents);
                }
                Op::Open { name, upper, create, truncate } => {
                    let (key, at) = path(name, upper);
                    let parent = key.rsplit_once('/').map_or("", |(parent, _)| parent);
                    let existed = self.files.contains_key(&key);
                    let expected = if directory(&self.files, &key) {
                        Err(StorageError::IsDirectory)
                    } else if existed && create == Create::New {
                        Err(StorageError::AlreadyExists)
                    } else if !existed && !parent.is_empty() && !directory(&self.files, parent) {
                        Err(StorageError::PathNotFound)
                    } else if !existed && create == Create::Never {
                        Err(StorageError::NotFound)
                    } else {
                        Ok(existed)
                    };
                    let got = host.open(&at, OpenHow { read: true, write: true, create, truncate });
                    prop_assert_eq!(got.map(|opened| opened.existed), expected);
                    if let Ok(opened) = got {
                        let contents = self.files.entry(key.clone()).or_default();
                        if truncate {
                            contents.clear();
                        }
                        prop_assert_eq!(opened.len, u64::try_from(contents.len()).unwrap());
                        prop_assert!(self.open.iter().all(|(token, _)| *token != opened.file), "開くたびに違う識別");
                        self.open.push((opened.file, key));
                    }
                }
                Op::Close(at) => if at < self.open.len() {
                    let (token, _) = self.open.remove(at);
                    host.close(token);
                },
                Op::Write { err: to_err, bytes } => {
                    prop_assert_eq!(host.write(if to_err { Stream::Err } else { Stream::Out }, &bytes), Ok(sake::host::Written::All));
                    if to_err { self.err.extend_from_slice(&bytes) } else { self.out.extend_from_slice(&bytes) }
                }
                Op::SoundOpen { stream, rate } => {
                    let sound = Sound::Open { stream: SoundStream(stream), format: SoundFormat { rate, channels: 1, sample: SoundSample::Signed16 } };
                    host.sound(sound.clone());
                    self.outputs.push(Output::Sound(sound));
                    // 2 秒分の 16 ビットのモノラル。
                    self.rings.insert(stream, (usize::try_from(rate.wrapping_mul(4)).unwrap(), Vec::new()));
                }
                Op::Play { stream, bytes } => {
                    let sound = Sound::Play { stream: SoundStream(stream), at: Instant::from_nanos(self.now), bytes: bytes.clone() };
                    host.sound(sound.clone());
                    self.outputs.push(Output::Sound(sound));
                    if let Some((capacity, queued)) = self.rings.get_mut(&stream) {
                        let room = capacity.saturating_sub(queued.len());
                        queued.extend(bytes.iter().take(room));
                    }
                }
                Op::Pull { stream, len } => {
                    let mut buffer = vec![0xAAu8; len];
                    prop_assert_eq!(host.pull(SoundStream(stream), &mut buffer), self.rings.contains_key(&stream));
                    prop_assert_eq!(host.ring(SoundStream(stream)).is_some(), self.rings.contains_key(&stream));
                    if let Some((_, queued)) = self.rings.get_mut(&stream) {
                        let taken: Vec<u8> = queued.drain(..len.min(queued.len())).collect();
                        prop_assert_eq!(buffer.get(..taken.len()), Some(taken.as_slice()));
                        prop_assert!(buffer.get(taken.len()..).unwrap_or_default().iter().all(|byte| *byte == 0), "足りない分は無音");
                    } else {
                        prop_assert!(buffer.iter().all(|byte| *byte == 0xAA), "流れが無ければ書かない");
                    }
                }
                Op::Frame { window } => {
                    let frame = Frame { window, left: 0, top: 0, width: 1, height: 1, at: Instant::from_nanos(self.now), shown: sake::host::Shown::Pixels(vec![1, 2, 3, 0]), shape: None, alpha: 255 };
                    host.frame(frame.clone());
                    self.outputs.push(Output::Frame(frame));
                }
                Op::Page { view, change, bytes } => {
                    let page = page_change(PageView(view), change, bytes, Instant::from_nanos(self.now));
                    host.page(page.clone());
                    self.outputs.push(Output::Page(page));
                }
                Op::AddInput { at, x } => {
                    let event = InputEvent::Move { x, y: 0 };
                    host.add_input(Instant::from_nanos(at), event.clone());
                    self.inputs.push((at, self.added, event));
                    self.added = self.added.wrapping_add(1);
                }
                Op::TakeInput => {
                    self.inputs.sort_by_key(|(at, order, _)| (*at, *order));
                    prop_assert_eq!(host.next_input(), self.inputs.first().map(|(at, _, _)| Instant::from_nanos(*at)));
                    let due = self.inputs.first().as_ref().is_some_and(|(at, _, _)| *at <= self.now);
                    let expected = if due { Some(self.inputs.remove(0).2) } else { None };
                    prop_assert_eq!(host.input(Instant::from_nanos(self.now)), expected);
                }
                Op::Sleep(by) => {
                    host.sleep_until(Instant::from_nanos(by));
                    self.now = self.now.max(by);
                }
                Op::Ran(steps) => {
                    host.ran(Work::steps(steps));
                    self.ran = self.ran.wrapping_add(steps);
                    self.now = self.now.wrapping_add(self.cost.wrapping_mul(steps));
                }
                Op::Cost(nanos) => {
                    host.set_behavior(Behavior { step_cost: Duration::from_nanos(nanos), halt_after: self.halt, ..Behavior::default() });
                    self.cost = nanos;
                }
                Op::Begin => {
                    let run = host.begin();
                    prop_assert!(!self.runs.contains(&run), "実行の識別は繰り返さない");
                    self.runs.push(run);
                }
            }
            Ok(())
        }

        /// 偽のホストから見えるものが模型と同じ。
        fn agree(&self, host: &mut FakeHost) -> Result<(), TestCaseError> {
            prop_assert_eq!(host.now(), Instant::from_nanos(self.now));
            prop_assert_eq!(host.wall().utc, Behavior::WALL.utc.wrapping_add(self.now / 100));
            prop_assert_eq!(host.halted(), self.halt.is_some_and(|after| self.ran >= after));
            prop_assert_eq!(host.open_files(), self.open.len());
            prop_assert_eq!(host.pending_inputs(), self.inputs.len());
            prop_assert_eq!(host.stdout(), self.out.as_slice());
            prop_assert_eq!(host.stderr(), self.err.as_slice());
            prop_assert_eq!(host.outputs(), self.outputs.as_slice());
            let sounds: Vec<Sound> = self.outputs.iter().filter_map(|output| if let Output::Sound(sound) = output { Some(sound.clone()) } else { None }).collect();
            let frames: Vec<Frame> = self.outputs.iter().filter_map(|output| if let Output::Frame(frame) = output { Some(frame.clone()) } else { None }).collect();
            let pages: Vec<Page> = self.outputs.iter().filter_map(|output| if let Output::Page(page) = output { Some(page.clone()) } else { None }).collect();
            prop_assert_eq!(host.pages(), pages);
            prop_assert_eq!(host.sounds(), sounds);
            prop_assert_eq!(host.frames(), frames);
            for (key, contents) in &self.files {
                prop_assert_eq!(host.file(key), Some(contents.as_slice()));
                prop_assert_eq!(host.file(&key.to_ascii_uppercase()), Some(contents.as_slice()));
            }
            prop_assert_eq!(host.file("none"), None);
            let seen = host.seen();
            prop_assert_eq!((seen.now, seen.ran, seen.waiting, seen.submitted, seen.cancels), (host.now(), self.ran, 0, host.submitted(), host.cancels()));
            prop_assert_eq!((seen.stdout.as_slice(), seen.stderr.as_slice()), (self.out.as_slice(), self.err.as_slice()));
            prop_assert_eq!((seen.outputs.as_slice(), seen.files.len(), seen.open.len(), seen.inputs.len()), (self.outputs.as_slice(), self.files.len(), self.open.len(), self.inputs.len()));
            Ok(())
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]
        #[test]
        fn the_fake_host_follows_the_model(ops in prop::collection::vec(op(), 0..48), step in 0u64..3, halt in prop::option::of(0u64..40)) {
            let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(step), halt_after: halt, ..Behavior::default() });
            let mut model = Model { cost: step, halt, ..Model::default() };
            for op in ops {
                model.step(&mut host, op)?;
                model.agree(&mut host)?;
            }
            prop_assert_eq!((host.submitted(), host.cancels(), host.next_ready()), (0, 0, Ready::Idle));
        }
    }
}
