//! 名前つきパイプを開く・閉じる・書く・読むの列を、開いた数と内容の列だけを持つ模型と比べる。

#[cfg(test)]
mod fifo {
    use std::collections::VecDeque;

    use proptest::prelude::*;
    use sake_files::store::InMemory;
    use sake_files::{Access, Create, Failure, Files, Identity, LastLink, Open, Path, Process, Refusal, Rules, Special, Start, Status, Time};

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Open(Access),
        Close(usize),
        Write(usize, u8),
        Read(usize, usize),
    }

    fn step() -> impl Strategy<Value = Step> {
        let access = prop_oneof![Just(Access::Read), Just(Access::Write), Just(Access::ReadWrite)];
        prop_oneof![
            access.prop_map(Step::Open),
            (0..8_usize).prop_map(Step::Close),
            (0..8_usize, 1..5_u8).prop_map(|(at, len)| Step::Write(at, len)),
            (0..8_usize, 1..5_usize).prop_map(|(at, len)| Step::Read(at, len)),
        ]
    }

    /// 開いた一つ。`quiet` は、開いたときに相手が居なければ、それまでに相手が開いた回数。
    struct Opened {
        fd: i32,
        access: Access,
        quiet: Option<u64>,
    }

    /// 開いているものと、開いた回数と、入っている内容。
    #[derive(Default)]
    struct Model {
        opened: Vec<Opened>,
        readers: u64,
        writers: u64,
        bytes: VecDeque<u8>,
    }

    impl Model {
        fn read_open(&self) -> bool {
            self.opened.iter().any(|one| one.access.reads())
        }

        fn write_open(&self) -> bool {
            self.opened.iter().any(|one| one.access.writes())
        }

        fn partnered(&self, one: &Opened) -> bool {
            match (one.access, one.quiet) {
                (Access::Read, Some(quiet)) => self.write_open() || self.writers != quiet,
                (Access::Write, Some(quiet)) => self.read_open() || self.readers != quiet,
                (Access::Read | Access::Write | Access::ReadWrite | Access::Path, _) => true,
            }
        }
    }

    fn files() -> Files<InMemory> {
        let identity = Identity { user: 1000, group: 1000 };
        let start = Start { process: Process(2), identity, root: identity, mode: 0o700, mask: 0o022, descriptors: 64, now: Time { seconds: 1, nanos: 0 } };
        let mut files = Files::new(Rules::LINUX, start, InMemory::new(1 << 24));
        files.make_node(Path::here(b"fifo"), Special::Fifo, 0o600).unwrap();
        files
    }

    fn how(access: Access) -> Open {
        Open { access, status: Status::NONBLOCK, create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn a_named_pipe_matches_a_model(steps in proptest::collection::vec(step(), 0..40)) {
            let mut files = files();
            let mut model = Model::default();
            for step in steps {
                match step {
                    Step::Open(access) => {
                        let answer = files.open(Path::here(b"fifo"), how(access));
                        if access == Access::Write && !model.read_open() {
                            prop_assert_eq!(answer, Err(Failure::Refused(Refusal::NothingThere)));
                            continue;
                        }
                        let quiet = match access {
                            Access::Read if !model.write_open() => Some(model.writers),
                            Access::Read | Access::Write | Access::ReadWrite | Access::Path => None,
                        };
                        model.readers = model.readers.saturating_add(u64::from(access.reads()));
                        model.writers = model.writers.saturating_add(u64::from(access.writes()));
                        model.opened.push(Opened { fd: answer.unwrap(), access, quiet });
                    }
                    Step::Close(at) if at < model.opened.len() => {
                        files.close(model.opened.remove(at).fd).unwrap();
                        if model.opened.is_empty() {
                            model.bytes.clear();
                        }
                    }
                    Step::Write(at, len) if at < model.opened.len() => {
                        let one = &model.opened[at];
                        let data = vec![len; usize::from(len)];
                        let answer = files.write(one.fd, &data).map(|_count| ());
                        if !one.access.writes() {
                            prop_assert_eq!(answer, Err(Failure::Refused(Refusal::BadDescriptor)));
                        } else if !model.read_open() {
                            prop_assert_eq!(answer, Err(Failure::Refused(Refusal::NoReader)));
                        } else {
                            prop_assert_eq!(answer, Ok(()));
                            model.bytes.extend(data);
                        }
                    }
                    Step::Read(at, len) if at < model.opened.len() => {
                        let one = &model.opened[at];
                        let mut out = vec![0; len];
                        let answer = files.read(one.fd, &mut out);
                        if !one.access.reads() {
                            prop_assert_eq!(answer, Err(Failure::Refused(Refusal::BadDescriptor)));
                        } else if model.bytes.is_empty() {
                            let wanted = if model.write_open() { Err(Failure::Refused(Refusal::WouldBlock)) } else { Ok(0) };
                            prop_assert_eq!(answer, wanted);
                        } else {
                            let count = len.min(model.bytes.len());
                            prop_assert_eq!(answer, Ok(count));
                            prop_assert_eq!(&out[..count], &model.bytes.drain(..count).collect::<Vec<_>>()[..]);
                        }
                    }
                    Step::Close(_) | Step::Write(..) | Step::Read(..) => {}
                }
                for one in &model.opened {
                    prop_assert_eq!(files.partnered(one.fd), Ok(model.partnered(one)));
                    prop_assert_eq!(files.queued(one.fd), Some(model.bytes.len()));
                    let ready = files.ready(one.fd).unwrap();
                    let gone = one.access.reads() && !model.write_open() && one.quiet != Some(model.writers);
                    prop_assert_eq!(ready.ended, gone);
                    prop_assert_eq!(ready.unread, one.access.writes() && !model.read_open());
                }
            }
        }
    }
}
