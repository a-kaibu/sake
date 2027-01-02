//! 起動の形: `+load` と、`LC_UNIXTHREAD` の動的リンクの実行ファイル。

use sake_mac::end::End;

use crate::runs;
use crate::screen::build;

const LC_MAIN: usize = 0x8000_0028;
const LC_UNIXTHREAD: u32 = 0x5;
/// `x86_THREAD_STATE64` とその語の数 (32 ビット)。
const THREAD_STATE: [u32; 2] = [4, 42];
/// `__TEXT` を置くずらす前の番地。
const TEXT: u64 = 0x1_0000_0000;

/// `at` からの `N` バイト。
fn taken<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    *bytes.get(at..).and_then(|rest| rest.first_chunk()).expect("ヘッダの中")
}

fn word(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_le_bytes(taken(bytes, at))).expect("usize")
}

/// `LC_MAIN` の実行ファイルを、同じ入口の `LC_UNIXTHREAD` の実行ファイルにする。コマンドの後ろの隙間を使う。
fn as_thread_start(mut file: Vec<u8>) -> Vec<u8> {
    let (count, size) = (word(&file, 16), word(&file, 20));
    let mut commands = Vec::new();
    let mut entry = None;
    let mut at: usize = 32;
    for _ in 0..count {
        let length = word(&file, at.saturating_add(4));
        if word(&file, at) == LC_MAIN {
            entry = Some(u64::from_le_bytes(taken(&file, at.saturating_add(8))));
        } else {
            commands.extend_from_slice(file.get(at..at.saturating_add(length)).expect("コマンド"));
        }
        at = at.saturating_add(length);
    }
    let mut registers = [0_u64; 21];
    let [.., rip, _, _, _, _] = &mut registers;
    *rip = TEXT.saturating_add(entry.expect("LC_MAIN"));
    for value in [LC_UNIXTHREAD, 184, THREAD_STATE[0], THREAD_STATE[1]] {
        commands.extend_from_slice(&value.to_le_bytes());
    }
    for value in registers {
        commands.extend_from_slice(&value.to_le_bytes());
    }
    let (old, new) = (size.saturating_add(32), commands.len().saturating_add(32));
    assert!(file.get(old..new).expect("隙間").iter().all(|byte| *byte == 0), "コマンドの後ろに隙間が無い");
    file.get_mut(32..new).expect("隙間").copy_from_slice(&commands);
    let length = u32::try_from(commands.len()).expect("u32").to_le_bytes();
    file.get_mut(20..24).expect("ヘッダ").copy_from_slice(&length);
    file
}

/// `+load` は上のクラスから呼ばれ、カテゴリはクラスの後 (kikizake の `mac/objc/appkit-load.m` と同じ源)。
#[test]
fn load_methods_run_before_main_in_the_order_of_the_runtime() {
    let (end, out) = runs::execute(&build("appkit-load", false), b"/private/tmp/a", &[b"a"], &[]);
    let golden = include_str!("../../../../guest/mac/golden/appkit-load.stdout");
    assert_eq!((end, String::from_utf8(out).unwrap()), (End::Exited(0), golden.to_owned()));
}

/// `start` から始まる実行ファイルは、引数の数を RSP の先頭から読み、`+load` の後で始まる。
#[test]
fn a_thread_start_program_reads_its_arguments_from_the_stack() {
    let (end, out) = runs::execute(&as_thread_start(build("thread-start", false)), b"/private/tmp/a", &[b"a", b"b"], &[]);
    assert_eq!((end, String::from_utf8(out).unwrap()), (End::Exited(7), "load\nstart 2 b\n".to_owned()));
}
