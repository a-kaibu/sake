use crate::foundation::library::COREFOUNDATION;
use super::{PAGE, STREAMS, WRAPPERS, library};
use crate::bind::{LIBICONV, LIBZ, SECURITY};
use crate::stdio::Function;

const BASE: u64 = 0x7000_0000;

fn word(code: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(*code.get(at..).unwrap().first_chunk().unwrap())
}

/// 関数はどれも、XNU の番号でシステムコールを呼び、失敗なら errno へ書く。番号は XNU の `syscalls.master` の値。
#[test]
fn every_function_makes_its_call() {
    let library = library(BASE);
    assert!(library.code.len() <= PAGE);
    assert_eq!(library.symbols.len(), WRAPPERS.len().saturating_add(7).saturating_add(36).saturating_add(23).saturating_add(23).saturating_add(20).saturating_add(21).saturating_add(39).saturating_add(20).saturating_add(4).saturating_add(5).saturating_add(1).saturating_add(15).saturating_add(6).saturating_add(7).saturating_add(1).saturating_add(10).saturating_add(4).saturating_add(13).saturating_add(2).saturating_add(6).saturating_add(1).saturating_add(6).saturating_add(5).saturating_add(6).saturating_add(1).saturating_add(8).saturating_add(3).saturating_add(4));
    let data_names: [&[u8]; 6] = [b"__NSConcreteGlobalBlock", b"__NSConcreteStackBlock", b"_abort", b"___stack_chk_fail", b"___stack_chk_guard", b"dyld_stub_binder"];
    // (システムコールを呼ぶ関数は、文字列の関数より前にある)
    let wrappers = library.symbols.iter().position(|(name, _)| *name == b"_abort").unwrap();
    for (name, at) in library.symbols.iter().take(wrappers).filter(|(name, _)| !data_names.contains(name)) {
        assert_eq!(at % 16, 0);
        assert_eq!(library.find(name), Some(*at));
        if *name == b"___error" {
            // lea の行き先は、次の命令の位置に距離を足した所
            let after = at.saturating_add(7);
            assert_eq!(after.saturating_add(usize::try_from(word(&library.code, at.saturating_add(3))).unwrap()), PAGE);
            continue;
        }
        // (`exit` は、システムコールの前に `_tlv_atexit`・`atexit` の関数と stdio の書き出しを呼ぶ)
        let at = &if *name == b"_exit" {
            assert_eq!(word(&library.code, at.saturating_add(4)), Function::NextTlvHandler.number());
            assert_eq!(word(&library.code, at.saturating_add(20)), Function::NextHandler.number());
            assert_eq!(word(&library.code, at.saturating_add(36)), Function::Flush.number());
            at.saturating_add(44)
        } else if *name == b"_send" || *name == b"_recv" {
            // (相手の番地の二つの引数は 0 にする)
            assert_eq!(library.code.get(*at..at.saturating_add(6)), Some(&[0x45, 0x31, 0xC0, 0x45, 0x31, 0xC9][..]));
            at.saturating_add(6)
        } else {
            *at
        };
        let number = word(&library.code, at.saturating_add(4));
        let expected: u32 = match *name {
            b"_exit" | b"__exit" => 1,
            b"_read" => 3,
            b"_write" => 4,
            b"_open" => 5,
            b"_close" => 6,
            b"_unlink" => 10,
            b"_getpid" => 20,
            b"_getuid" => 24,
            b"_geteuid" => 25,
            b"_getppid" => 39,
            b"_dup" => 41,
            b"_getegid" => 43,
            b"_getgid" => 47,
            b"_dup2" => 90,
            b"_mkdir" => 136,
            b"_rmdir" => 137,
            b"_symlink" => 57,
            b"_sysctl" => 202,
            b"_ioctl" => 54,
            b"_setuid" => 23,
            b"_setgid" => 181,
            b"_setgroups" => 80,
            b"_setpgid" => 82,
            b"_lstat$INODE64" => 340,
            b"_stat$INODE64" => 338,
            b"_fstat$INODE64" => 339,
            b"_lseek" => 199,
            b"_access" => 33,
            b"_faccessat" => 466,
            b"_utimes" => 138,
            b"_readv" => 120,
            b"_writev" => 121,
            b"_chdir" => 12,
            b"_chmod" => 15,
            b"_link" => 9,
            b"_readlink" => 58,
            b"_fsync" => 95,
            b"_rename" => 128,
            b"_munmap" => 73,
            b"_mprotect" => 74,
            b"_fcntl" => 92,
            b"_pread" => 153,
            b"_pwrite" => 154,
            b"_close$NOCANCEL" => 399,
            b"_kill" => 37,
            b"_sigaction" => 46,
            b"_sigprocmask" => 48,
            b"_sigpending" => 52,
            b"_sigaltstack" => 53,
            b"_recvfrom" | b"_recv" => 29,
            b"_getrusage" => 117,
            b"_getpgid" => 151,
            b"_getsid" => 310,
            b"_accept" => 30,
            b"_getpeername" => 31,
            b"_getsockname" => 32,
            b"_socket" => 97,
            b"_connect" => 98,
            b"_bind" => 104,
            b"_setsockopt" => 105,
            b"_listen" => 106,
            b"_getsockopt" => 118,
            b"_sendto" | b"_send" => 133,
            b"_shutdown" => 134,
            b"_poll" => 230,
            b"_select" | b"_select$1050" | b"_select$DARWIN_EXTSN" => 93,
            other => panic!("知らない名前 {other:?}"),
        };
        assert_eq!(number, 0x200_0000 | expected);
        let store = at.saturating_add(13);
        assert_eq!(library.code.get(store..store.saturating_add(2)), Some(&[0x89, 0x05][..]));
        let after = store.saturating_add(6);
        assert_eq!(after.saturating_add(usize::try_from(word(&library.code, store.saturating_add(2))).unwrap()), PAGE);
    }
    assert_eq!(library.find(b"_heapsort"), None);
}

/// `abort` と `__stack_chk_fail` は自分へ SIGABRT を送る。番人の値はデータの頁にあり、下のバイトが 0。
#[test]
fn aborting_and_the_guard() {
    let library = library(BASE);
    let at = library.find(b"_abort").unwrap();
    // 始めにホストを呼び (mov eax, 番号 ; syscall)、次に自分を終わらせる
    for (at, function) in [(at, Function::Flush), (library.find(b"___stack_chk_fail").unwrap(), Function::Smashed)] {
        assert_eq!(word(&library.code, at.saturating_add(1)), function.number());
        // sigprocmask の後に、自分へ SIGABRT を送る
        let raised = at.saturating_add(7).saturating_add(28);
        assert_eq!(word(&library.code, at.saturating_add(29)), 0x200_0030);
        assert_eq!(word(&library.code, raised.saturating_add(3)), 6);
        assert_eq!(word(&library.code, raised.saturating_add(8)), 0x200_0148);
    }
    let binder = library.find(b"dyld_stub_binder").unwrap();
    assert_eq!(library.code.get(binder..binder.saturating_add(2)), Some(&[0x0F, 0x0B][..]));
    let guard = library.find(b"___stack_chk_guard").unwrap();
    assert_eq!(guard.saturating_sub(PAGE), 8);
    let value = library.data.get(8..16).unwrap();
    assert_eq!(value.len(), 8);
    assert_eq!(value.first(), Some(&0));
    assert!(value.iter().any(|byte| *byte != 0));
}

/// 標準の流れの変数は `FILE` を指し、`FILE` の中には記述子の番号がある。
#[test]
fn the_streams_point_at_their_files() {
    let library = library(BASE);
    for ((name, descriptor), (value, number)) in STREAMS.into_iter().zip(library.streams) {
        assert_eq!(number, descriptor);
        let variable = library.find(name).unwrap().checked_sub(PAGE).unwrap();
        assert_eq!(library.data.get(variable..).and_then(<[u8]>::first_chunk), Some(&value.to_le_bytes()));
        let file = usize::try_from(value.checked_sub(BASE).unwrap()).unwrap().checked_sub(PAGE).unwrap();
        assert_eq!(library.data.get(file.saturating_add(18)), Some(&descriptor));
    }
    for function in Function::ALL {
        let call = function.number().to_le_bytes();
        assert!(library.code.windows(5).any(|bytes| bytes.first() == Some(&0xB8) && bytes.get(1..) == Some(&call[..])), "{function:?}");
    }
}

/// 作り方を特定できていない数学関数は、どれも呼ぶと止まる同じ呼び出しになる。
#[test]
fn unidentified_math_stops() {
    let library = library(BASE);
    let at = library.find(b"_sin").unwrap();
    for name in super::symbols::UNIDENTIFIED {
        assert_eq!(library.find(name), Some(at));
    }
    assert_eq!(library.code.get(at.saturating_add(1)..at.saturating_add(5)), Some(&Function::UnidentifiedMath.number().to_le_bytes()[..]));
}

proptest::proptest! {
    /// フレームワークの名前で引けるのは、そのフレームワークの関数だけ。
    #[test]
    fn frameworks_give_only_their_own_functions(name in proptest::prop_oneof!["_(CF|SecRandom)[A-Za-z]{0,30}", "_(inflate|deflate|iconv)[A-Za-z_]{0,8}", proptest::strategy::Just("_crc32".to_owned()), "_[A-Za-z_]{0,20}", proptest::strategy::Just("_CFRelease".to_owned()), proptest::strategy::Just("_SecRandomCopyBytes".to_owned()), proptest::strategy::Just("_printf".to_owned())]) {
        let library = library(0);
        let name = name.as_bytes();
        let found = library.find(name).is_some();
        proptest::prop_assert_eq!(library.framework(COREFOUNDATION, name).is_some(), found && name.starts_with(b"_CF"));
        proptest::prop_assert_eq!(library.framework(SECURITY, name).is_some(), name == b"_SecRandomCopyBytes");
        let text = std::str::from_utf8(name).unwrap();
        let compression = ["_zlibVersion", "_crc32", "_inflateInit_", "_inflate", "_inflateEnd", "_deflateInit_", "_deflate", "_deflateEnd"];
        proptest::prop_assert_eq!(library.framework(LIBZ, name).is_some(), compression.contains(&text));
        proptest::prop_assert_eq!(library.framework(LIBICONV, name).is_some(), ["_iconv_open", "_iconv", "_iconv_close"].contains(&text));
    }
}
