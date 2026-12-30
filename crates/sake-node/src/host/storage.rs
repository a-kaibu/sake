//! 記憶域の口と、JavaScript の答えの読み方。

use super::*;

/// 開き方を JavaScript へ渡す番号: 1 読む、2 書く、4 切り詰める、8 無ければ作る、16 新しく作る。
const fn how_bits(how: OpenHow) -> u32 {
    let create = match how.create {
        Create::Never => 0,
        Create::IfMissing => 8,
        Create::New => 16,
    };
    (if how.read { 1 } else { 0 }) | (if how.write { 2 } else { 0 }) | (if how.truncate { 4 } else { 0 }) | create
}

/// JavaScript の失敗の番号を戻す。知らない番号は止める失敗にする。
pub(super) fn storage_error(code: i64) -> StorageError {
    u32::try_from(code).ok().and_then(|code| StorageError::from_code(HostError::new(code))).absent(Absent::NotFound, StorageError::Failed)
}

impl Namespace for JsHost {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let joined = joined(path);
        let (token, existed, len, linked) = imports::open(&joined, how_bits(how)).map_err(|code| storage_error(i64::from(code)))?;
        Ok(Opened { file: FileToken(token), existed, len, linked })
    }

    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let joined = joined(path);
        let number = match change {
            Change::CreateDirectory => 0,
            Change::RemoveDirectory => 1,
            Change::RemoveFile => 2,
            Change::CreateTree => 3,
        };
        imports::change(&joined, number).map_err(|code| storage_error(i64::from(code)))
    }

    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        imports::relocate(&joined(from), &joined(to), relocation_bits(how)).map_err(storage_error)
    }

    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        imports::hard_link(&joined(existing), &joined(name)).map_err(|code| storage_error(i64::from(code)))
    }

    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        imports::identify(&joined(path)).map_err(|code| storage_error(i64::from(code)))
    }

    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let joined = joined(path);
        let bytes = imports::list(&joined).map_err(|code| storage_error(i64::from(code)))?;
        let mut listed = parse_listing(&bytes).ok_or(StorageError::Failed)?;
        listed.sort();
        Ok(listed)
    }

    fn close(&mut self, file: FileToken) {
        imports::close(file.0);
    }
}

impl Transfers for JsHost {
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match JsHost::transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: error.code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    fn next_ready(&mut self) -> Ready {
        // 要求は受けた時点で終端しているので、時刻の分からない要求は無い。
        if self.finished.is_empty() { Ready::Idle } else { Ready::At(Instant::ZERO) }
    }

    fn await_ready(&mut self, until: Option<Instant>) {
        let ready = self.next_ready();
        await_settled(self, ready, until);
    }
}

/// 移し方の番号 (node/runtime/namespace.mjs の relocate): 1 写す、2 先に在るファイルを置き換える、4 中身を 0 にして写す。
///
/// # 契約
/// - 後: 写すなら 1、0 で埋めて写すなら 5、置き換えるなら 2 を足した番号 @test(the_movecopy_scenario_on_node_matches_windows)
#[flux_rs::sig(fn(Relocation) -> u32{v: v <= 7})]
const fn relocation_bits(how: Relocation) -> u32 {
    let copy = match how.how {
        Relocate::Move => 0,
        Relocate::Copy => 1,
        Relocate::Reserve => 5,
    };
    copy | if how.replace { 2 } else { 0 }
}

/// 道筋の名前 (WTF-8) を 0 で区切って繋いだバイト (JavaScript の `names` が分ける)。名前は 0 を含まない
/// (ゲストの文字列の終わりの 0 は名前に入らず、`resolve` は制御文字の名前を拒む)。
///
/// # 契約
/// - 後: 各々の名前の WTF-8 のバイトを 0 で繋いだ並び @test(the_findfile_scenario_on_node_matches_windows)
fn joined(path: &HostPath) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (at, part) in path.parts().iter().enumerate() {
        if at > 0 {
            bytes.push(0);
        }
        bytes.extend_from_slice(part.as_bytes());
    }
    bytes
}

/// JavaScript の書いた並び (各々、名前の WTF-8 の長さ u32、名前、種類 u8 (0 ファイル、1 ディレクトリ)、長さ u64) を読む。
///
/// # 契約
/// - 拒む: 途中で切れた並び、WTF-8 でない名前、知らない種類は `None`
/// - 後: 並びの順の名前と種類 @test(the_findfile_scenario_on_node_matches_windows)
fn parse_listing(bytes: &[u8]) -> Option<Vec<Listed>> {
    let mut listed = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (len, after) = rest.split_first_chunk::<4>()?;
        let len = usize::try_from(u32::from_le_bytes(*len)).ok()?;
        let (name, after) = after.split_at_checked(len)?;
        let (kind, after) = after.split_first()?;
        let (size, after) = after.split_first_chunk::<8>()?;
        let name = Wtf8::from_bytes(name.to_vec())?;
        let kind = match kind {
            0 => ListedKind::File { len: u64::from_le_bytes(*size) },
            1 => ListedKind::Directory,
            _ => return None,
        };
        listed.push(Listed { name, kind });
        rest = after;
    }
    Some(listed)
}
