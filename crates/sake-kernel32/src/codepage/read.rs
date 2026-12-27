//! ゲストのバイト列と UTF-16 の列を、指定された長さまたは終わりの 0 まで読む。

use kome::ProcessId;
use sake::end::End;
use sake::guest::Va;
use sake::win::{Env, abi};
use sake::win::abi::Guest;

use super::Length;

/// ゲストのバイト列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` のバイト (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, Length) -> Result<Option<Vec<u8>>, End>)]
pub fn read_bytes(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u8>>, End> {
    match len {
        Length::Counted(count) => abi::read_vec(process, env, Va::new(at), sake::guest::host_len(count)).or_none(),
        Length::Terminated => Ok(abi::read_c_string(process, env, Va::new(at), usize::MAX).or_none()?.flatten().map(|mut bytes| {
            bytes.push(0);
            bytes
        })),
    }
}

/// ゲストの UTF-16 の列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` の UTF-16 (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, Length) -> Result<Option<Vec<u16>>, End>)]
pub fn read_units(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u16>>, End> {
    if matches!(len, Length::Terminated) {
        return Ok(abi::read_wide(process, env, Va::new(at), usize::MAX).or_none()?.flatten().map(|wide| {
            let mut units = wide.into_units();
            units.push(0);
            units
        }));
    }
    let mut units = Vec::new();
    let mut next = Va::new(at);
    loop {
        if let Length::Counted(count) = len
            && units.len() >= sake::guest::host_len(count)
        {
            return Ok(Some(units));
        }
        let Some(unit) = abi::read_value::<[u8; 2]>(process, env, next).or_none()? else { return Ok(None) };
        let unit = u16::from_le_bytes(unit);
        units.push(unit);
        next = next.wrapping_add(2);
    }
}
