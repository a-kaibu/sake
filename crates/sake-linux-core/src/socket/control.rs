//! `sendmsg` の補助の内容 (`cmsghdr` の並び) の確かめ (Linux の `__scm_send`・`scm_check_creds`)。

use crate::errno::Errno;
use sake_num::{Absent, OrAbsent};

/// SOL_SOCKET。
const SOCKET_LEVEL: u32 = 1;
/// SCM_RIGHTS。
const RIGHTS: u32 = 1;
/// SCM_CREDENTIALS。
const CREDENTIALS: u32 = 2;
/// `struct ucred` の長さ。
const UCRED: usize = 12;
/// 一つの呼び出しに添えられる長さ (`net.core.optmem_max` の既定)。
const MOST: u64 = 131_072;
/// 一つの呼び出しで渡せる記述子の数 (`SCM_MAX_FD`)。
pub const MOST_CARRIED: usize = 253;

/// 送る側のプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sender {
    /// プロセスの番号。
    pub process: u32,
    /// ユーザー (実と実効は同じ)。送る側の名前空間の番号。
    pub user: u32,
    /// グループ (実と実効は同じ)。送る側の名前空間の番号。
    pub group: u32,
    /// 他の資格を名乗れるか (始めの名前空間の特権の利用者)。
    pub privileged: bool,
}

/// 受け付けた後に、相手へ渡すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ancillary {
    /// 何も渡さない (資格は、`SO_PASSCRED` を頼んだ受け手にだけ見える)。
    Nothing,
    /// 記述子を渡す。並びの順。
    Descriptors(Vec<i32>),
    /// 特権のある利用者が、自分でない資格を名乗る。
    Impersonation,
}

/// 添える長さを写す前の確かめ。
///
/// # 契約
/// - 拒む: 長すぎれば ENOBUFS
/// - 後: 写す長さ @test(a_long_control_buffer_is_refused)
pub fn control_length(length: u64) -> Result<usize, Errno> {
    match usize::try_from(length) {
        Ok(short) if length <= MOST => Ok(short),
        Ok(_) | Err(_) => Err(Errno::NoBuffers),
    }
}

/// `bytes` の `cmsghdr` の並びを順に確かめる。`word` は `size_t` の長さ (4 か 8)。
///
/// 64 ビットのカーネルは、32 ビットのプロセスの並びを読み替える時 (`cmsghdr_from_user_compat_to_kern`) に全部の長さを
/// 先に確かめ、見出し一つに足りない並びを断る。64 ビットのプロセスの並びは、順に読み、足りない所で終わる。
///
/// # 契約
/// - 拒む: 長さが合わない組や知らない種類や、253 を超える記述子なら EINVAL、自分のものでない資格なら EPERM
/// - 後: 渡すもの @test(credentials_must_be_the_senders_own) @test(walking_stops_where_no_header_fits) @test(descriptors_are_gathered_in_order)
pub fn ancillary(bytes: &[u8], word: usize, sender: Sender) -> Result<Ancillary, Errno> {
    let messages = Messages { rest: bytes, word };
    if word == 4 && !bytes.is_empty() {
        let mut found = false;
        let mut ahead = messages.clone();
        while let Some(message) = ahead.message() {
            message?;
            found = true;
        }
        if !found {
            return Err(Errno::Invalid);
        }
    }
    let mut carried = Vec::new();
    let mut impersonates = false;
    let mut rest = messages;
    while let Some(message) = rest.message() {
        let Message { level, kind, data } = message?;
        if level != SOCKET_LEVEL {
            continue;
        }
        if kind == RIGHTS {
            // (番号に足りない端の内容は読まない)
            let (numbers, _) = data.as_chunks::<4>();
            if numbers.len() > MOST_CARRIED.saturating_sub(carried.len()) {
                return Err(Errno::Invalid);
            }
            carried.extend(numbers.iter().map(|number| i32::from_le_bytes(*number)));
        } else if kind == CREDENTIALS {
            if data.len() != UCRED {
                return Err(Errno::Invalid);
            }
            if matches!(claim(data, sender)?, Claim::Other) {
                impersonates = true;
            }
        } else {
            return Err(Errno::Invalid);
        }
    }
    Ok(if impersonates {
        Ancillary::Impersonation
    } else if carried.is_empty() {
        Ancillary::Nothing
    } else {
        Ancillary::Descriptors(carried)
    })
}

/// 長さの 64 ビットの値。
fn wide(length: usize) -> u64 {
    match u64::try_from(length) {
        Ok(wide) => wide,
        Err(std::num::TryFromIntError { .. }) => u64::MAX,
    }
}

/// 個数。番地の幅を超える数は、入るだけ。
fn narrowed(count: u64) -> usize {
    match usize::try_from(count) {
        Ok(count) => count,
        Err(std::num::TryFromIntError { .. }) => usize::MAX,
    }
}

/// `cmsghdr` の長さ。
const fn header_length(word: usize) -> usize {
    word.saturating_add(8)
}

/// 長さ `room` の補助の内容の置き場に入る記述子の数 (`scm_max_fds`)。
///
/// # 契約
/// - 後: 見出しの後に入る 4 バイトの組の数 @test(received_descriptors_fit_the_room)
#[must_use]
pub fn descriptors_fitting(room: u64, word: usize) -> usize {
    let after = room.saturating_sub(wide(header_length(word)));
    narrowed(after / 4)
}

/// 受けた記述子 `fds` を知らせる補助の内容と、`msg_controllen` に書く長さ。
///
/// # 契約
/// - 後: 記述子が無ければ空で長さ 0。長さは次の組の境までで、置き場の長さ `room` を超えない @test(received_descriptors_fit_the_room)
#[must_use]
pub fn rights(fds: &[i32], word: usize, room: u64) -> (Vec<u8>, u64) {
    if fds.is_empty() {
        return (Vec::new(), 0);
    }
    let length = header_length(word).saturating_add(fds.len().saturating_mul(4));
    let mut bytes: Vec<u8> = wide(length).to_le_bytes().into_iter().take(word).collect();
    bytes.extend(SOCKET_LEVEL.to_le_bytes());
    bytes.extend(RIGHTS.to_le_bytes());
    bytes.extend(fds.iter().flat_map(|fd| fd.to_le_bytes()));
    let taken = length.checked_next_multiple_of(word).absent(Absent::PastEnd, usize::MAX);
    (bytes, wide(taken).min(room))
}

/// 並びの一つの組。
struct Message<'a> {
    level: u32,
    kind: u32,
    data: &'a [u8],
}

/// まだ読んでいない並び。
#[derive(Clone)]
struct Messages<'a> {
    rest: &'a [u8],
    word: usize,
}

impl<'a> Messages<'a> {
    /// 次の組を取り出す。長さの合わない組は EINVAL で、そこで終わる。
    fn message(&mut self) -> Option<Result<Message<'a>, Errno>> {
        let header = if self.word == 8 { 16 } else { 12 };
        if self.rest.len() < header {
            return None;
        }
        let rest = self.rest;
        self.rest = &[];
        let (size, after) = rest.split_at_checked(self.word)?;
        let level = after.get(..4).map(narrow);
        let kind = after.get(4..8).map(narrow);
        let data = usize::try_from(little(size)).ok().and_then(|length| Some((length, rest.get(header..length)?)));
        let (Some(level), Some(kind), Some((length, data))) = (level, kind, data) else { return Some(Err(Errno::Invalid)) };
        // 次の組は `size_t` の境に始まる。
        self.rest = length.checked_next_multiple_of(self.word).and_then(|next| rest.get(next..)).absent(Absent::PastEnd, &[]);
        Some(Ok(Message { level, kind, data }))
    }
}

/// 名乗った資格。
enum Claim {
    Own,
    Other,
}

fn claim(data: &[u8], sender: Sender) -> Result<Claim, Errno> {
    let field = |at: usize| data.get(at..at.saturating_add(4)).map(narrow).ok_or(Errno::Invalid);
    let own = [(0, sender.process), (4, sender.user), (8, sender.group)];
    for (at, mine) in own {
        if field(at)? != mine {
            return if sender.privileged { Ok(Claim::Other) } else { Err(Errno::NotPermitted) };
        }
    }
    Ok(Claim::Own)
}

fn narrow(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |value, &byte| value << 8 | u32::from(byte))
}

fn little(bytes: &[u8]) -> u64 {
    bytes.iter().rev().fold(0, |value, &byte| value << 8 | u64::from(byte))
}

#[cfg(test)]
mod tests;
