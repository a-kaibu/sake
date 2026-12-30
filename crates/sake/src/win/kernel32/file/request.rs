//! 同期の読み書きの要求。

use kome::ProcessId;

use crate::guest::Va;
use crate::host::Payload;
use crate::win::abi;
use crate::win::env::Env;
use crate::win::env::abi::GuestError;

/// 同期の読み書きの、向きごとに違う部分。
pub(super) enum Request {
    /// ゲストの `buffer` へ `len` バイトまで読む。
    Read { buffer: Va, len: u32 },
    /// ファイルへ書く内容。
    Write { data: Payload },
    /// コンソールへ書く内容 (ホストは Vec で受けるので、ファイルへ書く形にすると写しが一つ増える)。
    Console { data: Vec<u8> },
}

impl Request {
    /// ゲストの `buffer` から書く内容を読む。ファイル (`to_file`) へもコンソールへも確保は一度。
    ///
    /// # 契約
    /// - 拒む: 読めない番地は [`GuestError`]
    /// - 後: `to_file` なら `Write`、そうでなければ `Console` @test(sake::guests filelock::the_default_host_matches_windows)
    pub(super) fn written(process: ProcessId, env: &mut Env<'_>, buffer: Va, len: usize, to_file: bool) -> Result<Request, GuestError> {
        if to_file { abi::read_payload(process, env, buffer, len).map(|data| Request::Write { data }) } else { abi::read_vec(process, env, buffer, len).map(|data| Request::Console { data }) }
    }
}
