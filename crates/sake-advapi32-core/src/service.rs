//! サービス制御マネージャー。sake の上ではプロセスはサービスでなく、利用者は昇格していないので、登録と起動はできない。
//!
//! Windows 実機 (guest/services.golden・x64services.golden) で測った規則:
//! - 昇格していない利用者に与えるアクセスは接続、列挙、鎖の状態の問い合わせ、読み取り制御。`MAXIMUM_ALLOWED` は与え、他は
//!   `ERROR_ACCESS_DENIED`、`ACCESS_SYSTEM_SECURITY` は `ERROR_PRIVILEGE_NOT_HELD`。
//! - データベースは NULL か大文字と小文字を区別しない `ServicesActive`。`ServicesFailed` は 1065、他は 123。
//! - `OpenService` はハンドル、NULL の名前 (487)、空か `/`・`\` のある名前 (123)、256 字を超える名前 (1783)、無いサービス (1060)
//!   の順に確かめる。
//! - 開けるサービスが無いので、サービスのハンドルを受ける関数はどのハンドルでも `ERROR_INVALID_HANDLE`。
//! - サービスでないプロセスの `StartServiceCtrlDispatcher` は初め 1063、後は 1056。
//! - サービスでないプロセスの `RegisterServiceCtrlHandler` は 0。最後のエラーは、起動の受け付けを呼ぶ前は 0xC0000005 で、後は変えない。

mod builtin;
pub mod calls;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use crate::cases::ServiceCase;
use crate::opened::Opened;

/// 初めのハンドル。
pub(crate) const FIRST: u32 = 0x00F0_0008;
/// サービスの名前の字数の上限。
const LONGEST_NAME: usize = 256;
/// 昇格していない利用者に与えるアクセス。
const GRANTED: u32 = 0x0002_0015;
/// `READ_CONTROL`。
const READ_CONTROL: u32 = 0x0002_0000;
/// `MAXIMUM_ALLOWED`。
const MAXIMUM: u32 = 0x0200_0000;
/// `ACCESS_SYSTEM_SECURITY`。
const SYSTEM_SECURITY: u32 = 0x0100_0000;
/// 汎用のアクセスと、マネージャーの持つアクセスへの写し。
const GENERIC: [(u32, u32); 4] =
    [(0x8000_0000, 0x0002_0014), (0x4000_0000, 0x0002_0022), (0x2000_0000, 0x0002_0009), (0x1000_0000, 0x000F_003F)];

/// 汎用のアクセスをマネージャーの持つアクセスに写し、`MAXIMUM_ALLOWED` を除いたもの。
fn mapped(access: u32) -> u32 {
    let mut wanted = access & !MAXIMUM;
    for (generic, mapped) in GENERIC {
        if wanted & generic != 0 {
            wanted = (wanted & !generic) | mapped;
        }
    }
    wanted
}

/// `access` で開いたマネージャーが、記述子を読めるか。
///
/// # 契約
/// - 後: `READ_CONTROL` を含むか `MAXIMUM_ALLOWED` なら真 @test(prop_only_read_control_reads_the_descriptor)
#[must_use]
pub fn reads_descriptor(access: u32) -> bool {
    access & MAXIMUM != 0 || mapped(access) & READ_CONTROL != 0
}

/// `OpenSCManager` の求めるアクセスを与えるか。
///
/// # 契約
/// - 後: 与える集まりの中なら `None`、外は失敗の番号 @test(prop_access_is_granted_inside_the_users_rights)
///
/// # Errors
/// 権限の無いアクセスと与えられないアクセスの両方。
pub fn denial(access: u32) -> Result<Option<WinError>, ServiceCase> {
    let wanted = mapped(access);
    let beyond = wanted & !(GRANTED | SYSTEM_SECURITY) != 0;
    match (wanted & SYSTEM_SECURITY != 0, beyond) {
        (true, true) => Err(ServiceCase::PrivilegeAndDenied),
        (true, false) => Ok(Some(WinError::PRIVILEGE_NOT_HELD)),
        (false, true) => Ok(Some(WinError::ACCESS_DENIED)),
        (false, false) => Ok(None),
    }
}

/// データベースの名前の誤り。
///
/// # 契約
/// - 後: `ServicesActive` は `None`、`ServicesFailed` は 1065、他は 123 @test(prop_only_the_two_databases_are_known)
#[must_use]
pub const fn database_error(name: &[u8]) -> Option<WinError> {
    if name.eq_ignore_ascii_case(b"ServicesActive") {
        None
    } else if name.eq_ignore_ascii_case(b"ServicesFailed") {
        Some(WinError::DATABASE_DOES_NOT_EXIST)
    } else {
        Some(WinError::INVALID_NAME)
    }
}

/// `length` 字の名前 `name` (ASCII の外の字は `None`) のサービスを開けない理由。
///
/// # 契約
/// - 後: 空か区切りのある名前は 123、256 字を超えれば 1783、他の入っていない名前は 1060 @test(prop_an_unknown_service_does_not_exist)
///
/// # Errors
/// 入っているサービスと、字数の分からない長い名前。
pub fn open_error(bytes: &[u8], length: Option<usize>) -> Result<WinError, ServiceCase> {
    if bytes.is_empty() || bytes.contains(&b'/') || bytes.contains(&b'\\') {
        return Ok(WinError::INVALID_NAME);
    }
    let length = length.ok_or(ServiceCase::UnreadableText)?;
    if length > LONGEST_NAME {
        Ok(WinError::BAD_STUB_DATA)
    } else if builtin::contains(bytes) {
        Err(ServiceCase::Builtin)
    } else {
        Ok(WinError::SERVICE_DOES_NOT_EXIST)
    }
}

/// 開いているマネージャーと、サービスの側の状態。
#[derive(Debug, Default, Save)]
pub struct Services {
    /// 閉じていないマネージャーのハンドル。
    pub managers: Opened,
    /// 記述子を読めるアクセスで開いたマネージャー。
    pub readers: BTreeSet<u32>,
    /// `StartServiceCtrlDispatcher` を呼んだか。
    dispatched: bool,
}

impl Services {
    /// サービスでないプロセスの `StartServiceCtrlDispatcher` の答え。
    ///
    /// # 契約
    /// - 後: 初めは 1063、後は 1056 @test(prop_only_the_first_dispatcher_tries_to_connect)
    pub const fn dispatch(&mut self) -> Answer {
        let error = if self.dispatched { WinError::SERVICE_ALREADY_RUNNING } else { WinError::FAILED_SERVICE_CONTROLLER_CONNECT };
        self.dispatched = true;
        Answer::fail(error, 0)
    }

    /// サービスでないプロセスの `RegisterServiceCtrlHandler` の答え。
    ///
    /// # 契約
    /// - 後: 0。起動の受け付けの前だけ最後のエラーを 0xC0000005 にする @test(prop_no_handler_is_registered)
    #[must_use]
    pub const fn refuse_handler(&self) -> Answer {
        if self.dispatched { Answer::new(0) } else { Answer::fail(WinError::HANDLER_OUTSIDE_SERVICE, 0) }
    }
}
