//! 記録との照合に失敗したとき、比べたバイト列と終了コードの違いを組み立てる。

use sake_guestbuild::apart;
use sake_guestbuild::record::{Measured, diagnostic, difference, matches};
use super::{Guest, Machine, Ran};

fn measured<'a>(guest: &'a Guest, changes: &'a str) -> Measured<'a> {
    Measured { changes, two_ways: guest.two_ways, same: &guest.same }
}

/// 指定された画素の差だけがあるか。
pub(super) fn apart_matches(guest: &Guest, golden: &[u8], got: &[u8], list: &str) -> Result<bool, String> {
    let text = |bytes| std::str::from_utf8(bytes).map_err(|error| format!("{}: {error}", guest.name));
    Ok(apart::agrees(text(got)?, text(golden)?, list))
}

/// 標準出力が記録に合うか。
pub(super) fn stdout_matches(guest: &Guest, golden: &[u8], got: &[u8], changes: Option<&str>) -> Result<bool, String> {
    matches(golden, changes.map(|changes| measured(guest, changes)), got).map_err(|why| format!("{}: {why}", guest.name))
}

/// 標準出力の照合に失敗したとき、実際に比べた記録との差を足す。
pub(super) fn stdout_wrong(wrong: &mut String, guest: &Guest, golden: &[u8], changes: Option<&str>, ran: &Ran) -> Result<(), String> {
    let diagnostic = diagnostic(golden, changes.map(|changes| measured(guest, changes)), &ran.stdout)?;
    wrong.push_str(&format!("標準出力:\n{diagnostic}標準エラー: {}\n", String::from_utf8_lossy(&ran.stderr)));
    Ok(())
}

/// 標準エラーが記録と違えばその差を足す。
pub(super) fn stderr_wrong(wrong: &mut String, golden: &[u8], got: &[u8]) {
    if golden != got {
        wrong.push_str(&format!("標準エラー:\n{}", difference(golden, got)));
    }
}

/// sake の終了コードは、ホストの都合で下位 8 ビットに切り詰める。
pub(super) fn exit_wrong(wrong: &mut String, machine: Machine, expected: u32, observed: Option<u32>) {
    let code = if machine == Machine::Sake { expected & 0xFF } else { expected };
    if observed != Some(code) {
        wrong.push_str(&format!("終了コード: {code} でない: {}\n", observed.map_or_else(|| "時間切れ".to_owned(), |code| code.to_string())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stderr_and_exit_differences_are_not_accepted() {
        let mut wrong = String::new();
        stderr_wrong(&mut wrong, b"same\r\n", b"same\r\n");
        exit_wrong(&mut wrong, Machine::Windows2025, 0x101, Some(0x101));
        exit_wrong(&mut wrong, Machine::Sake, 0x101, Some(1));
        assert!(wrong.is_empty());
        stderr_wrong(&mut wrong, b"old\r\n", b"new\r\n");
        assert!(wrong.contains("標準エラー:\n-1: old\n+1: new\n"));
        for (machine, observed) in [(Machine::Windows2025, Some(1)), (Machine::Sake, Some(0x101)), (Machine::Windows, None)] {
            let mut wrong = String::new();
            exit_wrong(&mut wrong, machine, 0x101, observed);
            assert!(!wrong.is_empty());
        }
    }
}
