//! ETW の提供者の関数 (`EventRegister`・`EventWrite` の組)。追跡のセッションは無いので、呼び手に見えるのは引数の確かめ、
//! ハンドル、提供者の特性を一度だけ受けること、スレッドの活動の番号。
//!
//! Windows 実機 (guest/etwprov.golden・x64etwprov.golden) で測った規則:
//! - 登録は GUID か受け取り先が NULL なら ERROR_INVALID_PARAMETER。
//! - `EventSetInformation` は区分、情報の NULL、ハンドル、中身の順に確かめる。特性は一つの登録に一度だけ受ける。
//! - 書き込みは記述子の NULL、ハンドルの順 (`EventWriteString` はハンドル、文字列の NULL の順) に確かめる。有効にしたセッションが無いので数とデータは見ない。
//! - ハンドルと中身の誤り (6・31・1392) は最後のエラーにも置く。引数の誤り (87・50) は `EventRegister` と
//!   `EventActivityIdControl` の知らない操作だけ置く。

pub mod calls;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;

/// 初めの登録のハンドル。
const FIRST: u64 = 0x0041_0000_0000_0008;
/// 登録のハンドルの間隔。
const STRIDE: u64 = 8;
/// 作った活動の番号の、数の後の 12 バイト。
const ACTIVITY_TAIL: [u8; 12] = *b"sake-etw-act";

/// 活動の番号 (GUID)。
pub type Activity = [u8; 16];

/// 一つの登録。
#[derive(Debug, Default, Save)]
struct Registration {
    /// 提供者の特性を受けたか。
    traits: bool,
}

/// 登録とスレッドの活動の番号。
#[derive(Debug, Default, Save)]
pub struct Etw {
    /// 解いていない登録。
    open: BTreeMap<u64, Registration>,
    /// これまでに成った登録の数。
    made: u64,
    /// これまでに作った活動の番号の数。
    created: u32,
    /// 0 でない活動の番号を持つスレッド。
    current: BTreeMap<ThreadId, Activity>,
}

impl Etw {
    /// 新しい登録のハンドル。数が尽きれば `None`。
    ///
    /// # 契約
    /// - 後: ハンドルは 0 でなく、開いている他のハンドルと違う @test(prop_handles_are_distinct_until_unregistered)
    pub fn register(&mut self) -> Option<u64> {
        let handle = self.made.checked_mul(STRIDE)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        self.open.insert(handle, Registration::default());
        Some(handle)
    }

    /// `handle` が開いた登録か。
    #[must_use]
    pub fn is_open(&self, handle: u64) -> bool {
        self.open.contains_key(&handle)
    }

    /// `handle` の登録を解いた状態 (NTSTATUS でなく Win32 の番号)。
    ///
    /// # 契約
    /// - 後: 開いた登録なら解いて成功、他は ERROR_INVALID_HANDLE @test(prop_handles_are_distinct_until_unregistered)
    pub fn unregister(&mut self, handle: u64) -> WinError {
        match self.open.remove(&handle) {
            Some(_) => WinError::SUCCESS,
            None => WinError::INVALID_HANDLE,
        }
    }

    /// `handle` の登録に提供者の特性を置く。`valid` は特性の形が合うか。受けた後の壊れた特性は測っていないので `None`。
    ///
    /// # 契約
    /// - 後: 開いていなければ 6。合わない特性は 1392 で何も置かない。二度目は 31 @test(traits_are_taken_once)
    pub fn set_traits(&mut self, handle: u64, valid: bool) -> Option<WinError> {
        let Some(registration) = self.open.get_mut(&handle) else {
            return Some(WinError::INVALID_HANDLE);
        };
        match (registration.traits, valid) {
            (false, true) => {
                registration.traits = true;
                Some(WinError::SUCCESS)
            }
            (false, false) => Some(WinError::FILE_CORRUPT),
            (true, true) => Some(WinError::GEN_FAILURE),
            (true, false) => None,
        }
    }

    /// `thread` の活動の番号 (置いていなければ 0)。
    #[must_use]
    pub fn activity(&self, thread: ThreadId) -> Activity {
        match self.current.get(&thread) {
            Some(activity) => *activity,
            None => [0; 16],
        }
    }

    /// `thread` の活動の番号を置く。
    pub fn set_activity(&mut self, thread: ThreadId, activity: Activity) {
        self.current.insert(thread, activity);
    }

    /// まだ渡していない活動の番号。数が尽きれば `None`。
    ///
    /// # 契約
    /// - 後: 0 でなく、前に作ったものと違う @test(prop_activities_are_distinct)
    pub fn create(&mut self) -> Option<Activity> {
        self.created = self.created.checked_add(1)?;
        let mut activity = [0; 16];
        let (number, tail) = activity.split_at_mut(4);
        number.copy_from_slice(&self.created.to_le_bytes());
        tail.copy_from_slice(&ACTIVITY_TAIL);
        Some(activity)
    }
}

/// 提供者の特性 (初めの 2 バイトが全体の長さ、次が 0 で終わる名前) の判定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Traits {
    /// 名前だけで終わる形。
    Named,
    /// 名前の終わりか長さが合わない形 (ERROR_FILE_CORRUPT)。
    Corrupt,
    /// 名前も入らない短さ (ERROR_INVALID_PARAMETER)。
    TooShort,
    /// 名前の後の項目などの測っていない形。
    Unmeasured,
}

impl Traits {
    /// `bytes` (呼び手が渡した長さの全て) の形。
    ///
    /// # 契約
    /// - 後: 3 バイト未満は `TooShort`、長さの欄が違えば `Corrupt`、名前の後に何も無ければ `Named` @test(traits_follow_the_measured_shapes)
    #[must_use]
    pub fn of(bytes: &[u8]) -> Traits {
        let (Some(low), Some(high)) = (bytes.first(), bytes.get(1)) else {
            return Traits::TooShort;
        };
        let declared = usize::from(u16::from_le_bytes([*low, *high]));
        if bytes.len() == 2 {
            return if declared == bytes.len() { Traits::TooShort } else { Traits::Unmeasured };
        }
        if declared != bytes.len() {
            return Traits::Corrupt;
        }
        let mut name_end = None;
        for (at, byte) in bytes.iter().enumerate() {
            if at >= 2 && *byte == 0 {
                name_end = Some(at);
                break;
            }
        }
        let Some(end) = name_end else {
            return Traits::Corrupt;
        };
        // 名前の終わりの 0 の後のバイト数。
        match bytes.len().checked_sub(end) {
            Some(1) => Traits::Named,
            Some(2) if bytes.last() == Some(&0) => Traits::Corrupt,
            _ => Traits::Unmeasured,
        }
    }
}
