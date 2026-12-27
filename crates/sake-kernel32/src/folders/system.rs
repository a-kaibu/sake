//! システムのディレクトリの名前を UTF-16 で書く関数と、機械の Windows のディレクトリの関数 (kernel32 の
//! `GetSystemDirectoryW`・`GetSystemWindowsDirectoryA`・`GetSystemWindowsDirectoryW`・`GetSystemWow64DirectoryW`・
//! `GetWindowsDirectoryW`)。
//!
//! 規則は ANSI の関数と同じで、大きさと長さを文字の形の単位で数える (guest/volinfo.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use crate::folders::{Chars, Out, SYSTEM, write_system_name};
use sake::win::kernel32::folders::{SYSTEM_WOW64, WINDOWS};

/// システムのディレクトリの名前の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetSystemDirectoryW", get_system_directory_w),
    api!(Kernel32, "GetSystemWindowsDirectoryA", get_system_windows_directory_a),
    api!(Kernel32, "GetSystemWindowsDirectoryW", get_system_windows_directory_w),
    api!(Kernel32, "GetSystemWow64DirectoryW", get_system_wow64_directory_w),
    api!(Kernel32, "GetWindowsDirectoryW", get_windows_directory_w),
];

/// GetSystemDirectoryA の W 版。
///
/// # 契約
/// - 拒む: `write_system_name` の拒むもの
/// - 後: `write_system_name` で `C:\\Windows\\system32` を書く @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_system_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, DataLength)) -> Result<Reply, End> {
    write_system_name(ctx, "GetSystemDirectoryW", Chars::Wide, &[WINDOWS, SYSTEM], Out { buffer: buffer.get(), size: size.0 })
}

/// 機械の Windows のディレクトリの名前を読む (sake の機械は利用者ごとの Windows のディレクトリを持たないので GetWindowsDirectoryA と同じ)。
///
/// # 契約
/// - 拒む: `write_system_name` の拒むもの
/// - 後: `write_system_name` で `C:\\Windows` を書く @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_system_windows_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, DataLength)) -> Result<Reply, End> {
    write_system_name(ctx, "GetSystemWindowsDirectoryA", Chars::Ansi, &[WINDOWS], Out { buffer: buffer.get(), size: size.0 })
}

/// GetSystemWindowsDirectoryA の W 版。
///
/// # 契約
/// - 拒む: `write_system_name` の拒むもの
/// - 後: `write_system_name` で `C:\\Windows` を書く @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_system_windows_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, DataLength)) -> Result<Reply, End> {
    write_system_name(ctx, "GetSystemWindowsDirectoryW", Chars::Wide, &[WINDOWS], Out { buffer: buffer.get(), size: size.0 })
}

/// GetSystemWow64DirectoryA の W 版。
///
/// # 契約
/// - 拒む: `write_system_name` の拒むもの
/// - 後: `write_system_name` で `C:\\Windows\\SysWOW64` を書く @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_system_wow64_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, DataLength)) -> Result<Reply, End> {
    write_system_name(ctx, "GetSystemWow64DirectoryW", Chars::Wide, &[WINDOWS, SYSTEM_WOW64], Out { buffer: buffer.get(), size: size.0 })
}

/// GetWindowsDirectoryA の W 版。
///
/// # 契約
/// - 拒む: `write_system_name` の拒むもの
/// - 後: `write_system_name` で `C:\\Windows` を書く @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_windows_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (Va, DataLength)) -> Result<Reply, End> {
    write_system_name(ctx, "GetWindowsDirectoryW", Chars::Wide, &[WINDOWS], Out { buffer: buffer.get(), size: size.0 })
}
