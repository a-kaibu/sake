//! 記述子の受け渡し (`SCM_RIGHTS`) と、相手の資格 (`SO_PEERCRED`) の性質。

mod common;

#[cfg(test)]
mod passing {
    use super::common;

    use proptest::prelude::*;
    use proptest::test_runner::TestCaseError;
    use sake_files::store::InMemory;
    use sake_files::{Credentials, Failure, Files, Refusal, SocketKind, Status};

    fn made() -> Result<(Files<InMemory>, i32, i32), Failure> {
        let mut files = common::files()?;
        let (one, other) = files.socket_pair(SocketKind::Stream, Status::NONE, false)?;
        Ok((files, one, other))
    }

    fn failed(failure: Failure) -> TestCaseError {
        TestCaseError::fail(format!("{failure:?}"))
    }

    /// 渡した側を閉じても、受け取った記述子は同じパイプを指す。受け取れなかったものは閉じる。
    fn check(pipes: usize, data: &[u8], most: usize) -> Result<(), TestCaseError> {
        let (mut files, one, other) = made().map_err(failed)?;
        let mut ends = Vec::new();
        for _ in 0..pipes {
            ends.push(files.pipe().map_err(failed)?);
        }
        let writes: Vec<i32> = ends.iter().map(|(_, write)| *write).collect();
        files.send_carrying(one, data, &writes).map_err(failed)?;
        for write in writes {
            files.close(write).map_err(failed)?;
        }
        prop_assert!(files.carries(other));
        let mut out = vec![0; data.len()];
        let (count, carried) = files.read_carrying(other, &mut out).map_err(failed)?;
        prop_assert_eq!(count, data.len());
        prop_assert!(!carried.is_empty() && !files.carries(other));
        let installed = files.install_carried(carried, most, false).map_err(failed)?;
        prop_assert_eq!(installed.fds.len(), pipes.min(most));
        prop_assert_eq!(installed.truncated, pipes > most);
        for (at, (read, _)) in ends.into_iter().enumerate() {
            let mut got = [0; 2];
            if let Some(&write) = installed.fds.get(at) {
                files.write(write, b"x").map_err(failed)?;
                prop_assert_eq!(files.read(read, &mut got), Ok(1));
                files.close(write).map_err(failed)?;
            }
            // (書く側が一つも残っていなければ、終わり)
            prop_assert_eq!(files.read(read, &mut got), Ok(0));
        }
        Ok(())
    }

    /// 読まれないまま受け手が閉じれば、渡したものも閉じる。
    fn check_lost(data: &[u8]) -> Result<(), TestCaseError> {
        let (mut files, one, other) = made().map_err(failed)?;
        let (read, write) = files.pipe().map_err(failed)?;
        files.send_carrying(one, data, &[write]).map_err(failed)?;
        files.close(write).map_err(failed)?;
        files.close(other).map_err(failed)?;
        let mut got = [0; 2];
        prop_assert_eq!(files.read(read, &mut got), Ok(0));
        prop_assert_eq!(files.send_carrying(one, data, &[99]), Err(Failure::Refused(Refusal::BadDescriptor)));
        Ok(())
    }

    /// 詰まるまで送った分だけが、順のまま読める。読み切れば、また入る。
    fn check_filled(data: &[u8]) -> Result<(), TestCaseError> {
        let (mut files, one, other) = made().map_err(failed)?;
        let mut sent = Vec::new();
        loop {
            match files.socket_send(one, data) {
                Ok(count) => {
                    prop_assert!(count > 0 && count <= data.len());
                    sent.extend_from_slice(&data[..count]);
                }
                Err(refused) => {
                    prop_assert_eq!(refused, Failure::Refused(Refusal::WouldBlock));
                    break;
                }
            }
        }
        let mut got = Vec::new();
        let mut piece = vec![0; 1 << 16];
        while got.len() < sent.len() {
            let count = files.read(other, &mut piece).map_err(failed)?;
            prop_assert!(count > 0);
            got.extend_from_slice(&piece[..count]);
        }
        prop_assert_eq!(got, sent);
        prop_assert!(files.socket_send(one, data).is_ok());
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        #[test]
        fn passed_descriptors_reach_the_same_pipes(pipes in 1usize..5, data in prop::collection::vec(any::<u8>(), 1..100), most in 0usize..6) {
            check(pipes, &data, most)?;
        }

        #[test]
        fn what_nobody_receives_is_closed(data in prop::collection::vec(any::<u8>(), 1..100)) {
            check_lost(&data)?;
        }

        #[test]
        fn a_full_stream_takes_only_what_can_be_read(data in prop::collection::vec(any::<u8>(), 200..5000)) {
            check_filled(&data)?;
        }

        #[test]
        fn a_pair_knows_who_made_it(stream in any::<bool>()) {
            let mut files = common::files().map_err(failed)?;
            let kind = if stream { SocketKind::Stream } else { SocketKind::Datagram };
            let (one, other) = files.socket_pair(kind, Status::NONE, false).map_err(failed)?;
            let lone = files.socket(kind, Status::NONE, false).map_err(failed)?;
            let maker = Some(Credentials { process: 2, identity: common::OWNER });
            prop_assert_eq!(files.peer_credentials(one), Ok(maker));
            prop_assert_eq!(files.peer_credentials(other), Ok(maker));
            prop_assert_eq!(files.peer_credentials(lone), Ok(None));
        }
    }
}
