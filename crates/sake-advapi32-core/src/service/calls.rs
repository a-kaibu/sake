//! サービスの関数。

use sake_winapi::args::{Handle, Number};
pub use sake_winapi::args::{Ansi, Wide};
use sake_winapi::encoding::{Encoding, Form};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::PointerList;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{FIRST, LONGEST_NAME, Services, database_error, denial, open_error};
use crate::cases::ServiceCase;

/// 名前を読む上限 (終わりの 0 を含む字数)。
const TEXT_LIMIT: usize = 1024;

/// 関数の借りる状態。
pub struct Controlling<'a> {
    /// 開いたマネージャー。
    pub services: &'a mut Services,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

fn case(case: ServiceCase) -> Halt {
    Halt::Refused(case.into())
}

/// 読んだ名前。
struct Name {
    /// A はバイト、W は ASCII の外の字を 0x80 にしたもの。
    bytes: Vec<u8>,
    /// 字数。ASCII の外の字のある A の名前は分からない。
    length: Option<usize>,
}

/// `at` の名前を読む。
fn name(guest: &mut Guest<'_>, at: Va, encoding: Encoding) -> Result<Name, Halt> {
    let read = match encoding {
        Encoding::Ansi => refuse_fault(guest.c_string(at, TEXT_LIMIT), ServiceCase::UnreadableText)?.map(|bytes| {
            let length = (bytes.is_ascii() || bytes.len() <= LONGEST_NAME).then_some(bytes.len());
            Name { bytes, length }
        }),
        Encoding::Wide => refuse_fault(guest.wide_string(at, TEXT_LIMIT), ServiceCase::UnreadableText)?.map(|units| {
            let mut bytes = Vec::with_capacity(units.len());
            for unit in &units {
                bytes.push(match u8::try_from(*unit) {
                    Ok(byte) if byte.is_ascii() => byte,
                    _ => 0x80,
                });
            }
            Name { length: Some(units.len()), bytes }
        }),
    };
    read.ok_or(case(ServiceCase::UnreadableText))
}

/// `OpenSCManager(機械, データベース, アクセス)`。
///
/// # 契約
/// - 拒む: 空でない機械の名前、読めない名前、開けないデータベースと与えられないアクセスの両方
/// - 後: 与えるアクセスなら新しいハンドルと最後のエラー 0、他は 0 と失敗の番号 @test(prop_a_refused_open_gives_no_handle)
fn open_manager(state: Controlling<'_>, (machine, database, access): (Va, Va, Number), encoding: Encoding) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    if machine.get() != 0 && !name(&mut guest, machine, encoding)?.bytes.is_empty() {
        return Err(case(ServiceCase::RemoteMachine));
    }
    let unknown = if database.get() == 0 { None } else { database_error(&name(&mut guest, database, encoding)?.bytes) };
    let denied = denial(access.0).map_err(case)?;
    match (unknown, denied) {
        (Some(_), Some(_)) => Err(case(ServiceCase::DatabaseAndAccess)),
        (Some(error), None) | (None, Some(error)) => Ok(Answer::fail(error, 0)),
        (None, None) => {
            let (handle, _) = state.services.managers.add(FIRST).ok_or(case(ServiceCase::HandlesExhausted))?;
            Ok(Answer::fail(WinError::SUCCESS, handle))
        }
    }
}

/// `OpenSCManagerA` と `OpenSCManagerW`。
///
/// # Errors
/// 扱わない使い方と読めない名前。
pub fn open_sc_manager<F: Form>(state: Controlling<'_>, args: (Va, Va, Number)) -> Result<Answer, Halt> {
    open_manager(state, args, F::ENCODING)
}

/// `OpenService(マネージャー, 名前, アクセス)`。
///
/// # 契約
/// - 拒む: 入っているサービス、読めない名前
/// - 後: 開けるサービスが無いので 0 と失敗の番号 @test(prop_no_service_is_opened)
fn open(state: Controlling<'_>, (manager, service, _): (Handle, Va, Number), encoding: Encoding) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    let error = if !state.services.managers.is_open(manager.0) {
        WinError::INVALID_HANDLE
    } else if service.get() == 0 {
        WinError::INVALID_ADDRESS
    } else {
        let read = name(&mut guest, service, encoding)?;
        open_error(&read.bytes, read.length).map_err(case)?
    };
    Ok(Answer::fail(error, 0))
}

/// `OpenServiceA` と `OpenServiceW`。
///
/// # Errors
/// 扱わない使い方と読めない名前。
pub fn open_service<F: Form>(state: Controlling<'_>, args: (Handle, Va, Number)) -> Result<Answer, Halt> {
    open(state, args, F::ENCODING)
}

/// `CreateService` の引数: マネージャー、名前、表示の名前、アクセス、型、起動、誤りの扱い、パス、組、札、依存、利用者、パスワード。
pub type Created = (Handle, Va, Va, Number, Number, Number, Number, Va, Va, Va, Va, Va, Va);

/// `CreateServiceA` と `CreateServiceW`。マネージャーを作るアクセスで開けないので、登録はできない。
///
/// # 契約
/// - 拒む: 空の名前、NULL の実行ファイルのパス
/// - 後: 開いていないマネージャーは 6、NULL の名前は 487、他は 5 @test(prop_no_service_is_created)
///
/// # Errors
/// 扱わない使い方と読めない名前。
pub fn create_service<F: Form>(state: Controlling<'_>, args: Created) -> Result<Answer, Halt> {
    let (manager, service, _, _, _, _, _, path, ..) = args;
    let mut guest = state.guest;
    let error = if !state.services.managers.is_open(manager.0) {
        WinError::INVALID_HANDLE
    } else if service.get() == 0 {
        WinError::INVALID_ADDRESS
    } else if path.get() == 0 || name(&mut guest, service, F::ENCODING)?.bytes.is_empty() {
        return Err(case(ServiceCase::UnmeasuredCreate));
    } else {
        WinError::ACCESS_DENIED
    };
    Ok(Answer::fail(error, 0))
}

/// `CloseServiceHandle(ハンドル)`。
///
/// # Errors
/// なし。
pub fn close_service_handle(state: Controlling<'_>, (handle,): (Handle,)) -> Result<Answer, Halt> {
    Ok(state.services.managers.close(handle.0))
}

/// サービスのハンドルを受ける関数の答え。開けるサービスが無いので、どのハンドルも違う。
const fn no_service() -> Answer {
    Answer::fail(WinError::INVALID_HANDLE, 0)
}

/// `QueryServiceStatus(サービス, 状態)`。
///
/// # 契約
/// - 拒む: NULL の受け取り先
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// NULL の受け取り先。
pub fn query_service_status(_: Controlling<'_>, (_, status): (Handle, Va)) -> Result<Answer, Halt> {
    if status.get() == 0 { Err(case(ServiceCase::UnmeasuredReceiver)) } else { Ok(no_service()) }
}

/// `QueryServiceStatusEx(サービス, 区分, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_status_ex(_: Controlling<'_>, _: (Handle, Number, Va, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `ControlService(サービス, 指図, 状態)`。
///
/// # 契約
/// - 拒む: NULL の受け取り先
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// NULL の受け取り先。
pub fn control_service(_: Controlling<'_>, (_, _, status): (Handle, Number, Va)) -> Result<Answer, Halt> {
    if status.get() == 0 { Err(case(ServiceCase::UnmeasuredReceiver)) } else { Ok(no_service()) }
}

/// `DeleteService(サービス)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn delete_service(_: Controlling<'_>, _: (Handle,)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `StartServiceA` と `StartServiceW(サービス, 数, 引数)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn start_service(_: Controlling<'_>, _: (Handle, Number, PointerList)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `QueryServiceConfigA` と `QueryServiceConfigW(サービス, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_config(_: Controlling<'_>, _: (Handle, Ptr, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `QueryServiceConfig2W(サービス, 区分, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_detail(_: Controlling<'_>, _: (Handle, Number, Ptr, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `QueryServiceObjectSecurity(サービス, 区分, 記述子, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_object_security(_: Controlling<'_>, _: (Handle, Number, Handle, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `SetServiceObjectSecurity(サービス, 区分, 記述子)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn set_service_object_security(_: Controlling<'_>, _: (Handle, Number, Handle)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `ChangeServiceConfig` の引数: サービス、型、起動、誤りの扱い、パス、組、札、依存、利用者、パスワード、表示の名前。
pub type Changed = (Handle, Number, Number, Number, Va, Va, Va, Va, Va, Va, Va);

/// `ChangeServiceConfigA` と `ChangeServiceConfigW`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn change_service_config(_: Controlling<'_>, _: Changed) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `ChangeServiceConfig2A` と `ChangeServiceConfig2W(サービス, 区分, 中身)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn change_service_detail(_: Controlling<'_>, _: (Handle, Number, Ptr)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `SetServiceStatus(状態のハンドル, 状態)`。サービスでないプロセスは状態のハンドルを持たない。
///
/// # 契約
/// - 拒む: 0 でないハンドル (Windows は番地として読んで落ちる)
/// - 後: 0 のハンドルは `ERROR_INVALID_HANDLE` @test(prop_service_functions_take_no_handle)
///
/// # Errors
/// 0 でないハンドル。
pub fn set_service_status(_: Controlling<'_>, (handle, _): (Handle, Va)) -> Result<Answer, Halt> {
    if handle.0 == 0 { Ok(no_service()) } else { Err(case(ServiceCase::StatusHandle)) }
}

/// `StartServiceCtrlDispatcherA` と `StartServiceCtrlDispatcherW(表)`。
///
/// # 契約
/// - 拒む: NULL か最初の名前が NULL の表、読めない表
/// - 後: 初めは 1063、後は 1056 @test(prop_the_dispatcher_needs_a_table)
///
/// # Errors
/// 扱わない表。
pub fn start_service_ctrl_dispatcher(state: Controlling<'_>, (table,): (Ptr,)) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    let table = table.near().filter(|table| table.get() != 0).ok_or(case(ServiceCase::UnmeasuredTable))?;
    if refuse_fault(guest.read::<4>(table), ServiceCase::UnmeasuredTable)? == [0; 4] {
        return Err(case(ServiceCase::UnmeasuredTable));
    }
    Ok(state.services.dispatch())
}

/// `RegisterServiceCtrlHandlerA` と `RegisterServiceCtrlHandlerW(名前, 関数)`。
///
/// # 契約
/// - 拒む: NULL の名前か関数
/// - 後: 0。起動の受け付けを呼ぶ前は最後のエラーが 0xC0000005 で、後は変えない @test(prop_no_handler_is_registered)
///
/// # Errors
/// NULL の引数。
pub fn register_service_ctrl_handler(state: Controlling<'_>, (service, handler): (Va, Ptr)) -> Result<Answer, Halt> {
    if service.get() == 0 || handler == Ptr::new(0) {
        Err(case(ServiceCase::UnmeasuredHandler))
    } else {
        Ok(state.services.refuse_handler())
    }
}

#[cfg(test)]
mod tests;
