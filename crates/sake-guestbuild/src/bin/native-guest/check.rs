//! 実機と記録の照合と、違った所の報告。

use std::{fs, path::Path};
use sake_guestbuild::apart;
use sake_guestbuild::record::{Measured, diagnostic, difference, matches};
use super::{Guest, Machine, Ran, SOURCES, at};

/// この機械の記録を作る差分 (測っていなければ元の記録)。
fn changes(machine: Machine, guest: &Guest) -> Result<Option<String>, String> {
    let changes = Path::new(SOURCES).join("windows-2025").join(format!("{}.diff", guest.name));
    if machine == Machine::Windows2025 && changes.is_file() {
        Ok(Some(fs::read_to_string(&changes).map_err(at(&changes))?))
    } else {
        Ok(None)
    }
}

/// 標準出力が記録に合うか。sake の実ホストは、一覧 (guest/<名前>.apart) の画素の差 1 を試験の照合と同じく許す。
pub(super) fn stdout_matches(machine: Machine, guest: &Guest, golden: &[u8], got: &[u8]) -> Result<bool, String> {
    if machine == Machine::Sake && let Some(list) = apart::listed(Path::new(SOURCES), &guest.name)? {
        let text = |bytes| std::str::from_utf8(bytes).map_err(|error| format!("{}: {error}", guest.name));
        return Ok(apart::agrees(text(got)?, text(golden)?, &list));
    }
    let changes = changes(machine, guest)?;
    let measured = changes.as_deref().map(|changes| Measured { changes, two_ways: guest.two_ways, same: &guest.same });
    matches(golden, measured, got).map_err(|why| format!("{}: {why}", guest.name))
}

/// 記録と違えば、その差を出して `false`。
pub(super) fn check(machine: Machine, guest: &Guest, ran: &Ran) -> Result<bool, String> {
    let (who, name) = (machine.name(), &guest.name);
    let read = |kind: &str| {
        let path = Path::new(SOURCES).join(format!("{name}.{kind}"));
        fs::read(&path).map_err(at(&path))
    };
    let golden = read("golden")?;
    let mut wrong = String::new();
    if !stdout_matches(machine, guest, &golden, &ran.stdout)? {
        let changes = changes(machine, guest)?;
        let measured = changes.as_deref().map(|changes| Measured { changes, two_ways: guest.two_ways, same: &guest.same });
        let diagnostic = diagnostic(&golden, measured, &ran.stdout)?;
        wrong.push_str(&format!("標準出力:\n{diagnostic}標準エラー: {}\n", String::from_utf8_lossy(&ran.stderr)));
    }
    if guest.stderr {
        let golden = read("stderr")?;
        if golden != ran.stderr {
            wrong.push_str(&format!("標準エラー:\n{}", difference(&golden, &ran.stderr)));
        }
    }
    // sake の終了コードは、ホストの都合で下位 8 ビットに切り詰める。
    let code = if machine == Machine::Sake { guest.exit_code() & 0xFF } else { guest.exit_code() };
    if ran.code != Some(code) {
        wrong.push_str(&format!("終了コード: {code} でない: {}\n", ran.code.map_or_else(|| "時間切れ".to_owned(), |code| code.to_string())));
    }
    if wrong.is_empty() {
        println!("ok        {who} {name}");
    } else {
        eprintln!("{who} の {name} が記録と違う\n{wrong}");
    }
    Ok(wrong.is_empty())
}

