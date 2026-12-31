//! 同じシステムコールの行を、この機械の Linux と sake とで動かして比べる道具。

use std::fmt::Write as _;
use std::os::unix::fs::{PermissionsExt as _, chown};
use std::path::Path;
use std::process::Command;

use proptest::prelude::*;
use sake_files::Reading;
use sake_harness::Scratch;
use sake_jit::WideJit;
use sake_linux::abi::Abi;
use sake_linux::machine::{Arm64, I386, X64};
use sake_linux::stack::Identity;
use sake_testkit::linux;
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;

use crate::arm64;
use crate::x86_64;
use crate::on_sake::{Seen, Start, jit, on, reading};
use crate::real::{Finish, LIMITS, NOBODY, Tried, owner, watch};
use crate::settle::settle;

/// 命令の数の上限。
const STEPS: u64 = 4_000_000_000;

/// 環境。
const ENVIRONMENT: [(&str, &str); 1] = [("LANG", "C")];

/// この機械の Linux で動かすゲストの CPU。
pub(super) const HERE: &[Abi] = if cfg!(target_arch = "aarch64") { &[Abi::Arm64] } else { &[Abi::I386, Abi::X64] };

/// `abi` の呼び出しのゲスト。
const fn guest(abi: Abi) -> &'static [u8] {
    match abi {
        Abi::I386 => linux::CALLS,
        Abi::Arm64 => linux::arm64::CALLS,
        Abi::X64 => linux::x64::CALLS,
    }
}

/// `abi` のゲストを置くファイルの名前と、setarch の名乗る CPU の名前。
const fn named(abi: Abi) -> (&'static str, &'static str) {
    match abi {
        Abi::I386 => ("i386", "i386"),
        Abi::Arm64 => ("arm64", "aarch64"),
        Abi::X64 => ("x64", "x86_64"),
    }
}

/// i386 の行 `lines` を、`abi` のシステムコールの行にする。
pub(super) fn spoken(abi: Abi, lines: &str) -> String {
    match abi {
        Abi::I386 => lines.to_owned(),
        Abi::Arm64 => arm64::lines(lines),
        Abi::X64 => x86_64::lines(lines),
    }
}

/// `abi` の行 `lines` への、sake の答え。
pub(super) fn sake(abi: Abi, identity: Identity, reading: Reading, lines: &str) -> Tried<Seen> {
    let start = |exe| Start { path: "/bin/guest", exe, arguments: &[], environment: &ENVIRONMENT, identity, input: lines.as_bytes(), libraries: &[] };
    let mut seen = match abi {
        Abi::I386 => on(I386::new(&mut jit()?), &start(linux::CALLS), reading, STEPS)?,
        Abi::Arm64 => {
            let wasmi = Wasmi::<sake_ssa::arm64::Arm64>::new().map_err(|failure| format!("{failure:?}"))?;
            let mut executor = WideJit(WideTranslator::new(wasmi, Profile::OPTIMIZING, Limits::DEFAULT));
            on(Arm64::new(&mut executor), &start(linux::arm64::CALLS), reading, STEPS)?
        }
        Abi::X64 => {
            let wasmi = Wasmi::<sake_ssa::x64::X64>::new().map_err(|failure| format!("{failure:?}"))?;
            let mut executor = WideJit(WideTranslator::new(wasmi, Profile::OPTIMIZING, Limits::DEFAULT));
            on(X64::new(&mut executor), &start(linux::x64::CALLS), reading, STEPS)?
        }
    };
    seen.out = settle(abi, lines, &seen.out, "/home/sake");
    Ok(seen)
}

/// この機械と sake で照合する道具。
pub(super) struct Bench {
    /// ゲストを置いた所。
    guest: Scratch,
    /// 使う人とグループ。
    owner: (u32, u32),
}

impl Bench {
    pub(super) fn new() -> Tried<Bench> {
        let owner = owner()?;
        let guest = Scratch::new("linux")?;
        for abi in HERE {
            let path = guest.path().join(named(*abi).0);
            std::fs::create_dir(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            let path = path.join("guest");
            std::fs::write(&path, self::guest(*abi))?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(Bench { guest, owner })
    }

    /// `abi` の行 `lines` への、Linux の tmpfs の答え。
    pub(super) fn native(&self, abi: Abi, lines: &str) -> Tried<(Seen, Identity)> {
        assert!(!syncs_the_disk(lines), "本物の sync は全てのディスクの書き出しを待つ。sake だけの試験で確かめる");
        let base = Scratch::under(Path::new("/dev/shm"), "files")?;
        std::fs::set_permissions(base.path(), std::fs::Permissions::from_mode(0o700))?;
        chown(base.path(), Some(self.owner.0), Some(self.owner.1))?;
        let mut command = Command::new("/usr/bin/prlimit");
        command.args(LIMITS);
        if self.owner.0 == NOBODY {
            command.args(["/usr/bin/setpriv", "--reuid=65534", "--regid=65534", "--clear-groups"]);
        }
        let (directory, cpu) = named(abi);
        command.args(["/usr/bin/setarch", cpu, "-R"]).arg(self.guest.path().join(directory).join("guest")).current_dir(base.path());
        let (mut seen, identity) = watch(command, self.owner, &ENVIRONMENT, lines.as_bytes()).map(Seen::of)?;
        seen.out = settle(abi, lines, &seen.out, base.path().to_str().ok_or("名前が UTF-8 でない")?);
        Ok((seen, identity))
    }

    /// i386 の行 `lines` を、この機械の CPU の行にして呼んだ答えの、この機械の Linux と sake とで違う所。
    pub(super) fn wrong(&self, lines: &str) -> Tried<Vec<String>> {
        let mut wrong = Vec::new();
        for abi in HERE {
            wrong.extend(self.wrong_as(*abi, &spoken(*abi, lines))?);
        }
        Ok(wrong)
    }

    /// `abi` の行 `lines` への答えの、この機械の Linux と sake とで違う所。
    pub(super) fn wrong_as(&self, abi: Abi, lines: &str) -> Tried<Vec<String>> {
        let (linux, identity) = self.native(abi, lines)?;
        if linux.end != Finish::Exited(0) {
            return Err(format!("{abi:?}: Linux で {:?} で終わった", linux.end).into());
        }
        let sake = sake(abi, identity, reading()?, lines)?;
        Ok(Bench::differences(lines, &sake, &linux).into_iter().map(|wrong| format!("{abi:?}: {wrong}")).collect())
    }

    /// i386 の行 `lines` の答えが、この機械の Linux と sake で同じ。
    pub(super) fn agree(&self, lines: &str) -> Result<(), TestCaseError> {
        let wrong = self.wrong(lines).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert!(wrong.is_empty(), "{} 件:\n{}", wrong.len(), wrong[..wrong.len().min(6)].join("\n\n"));
        Ok(())
    }

    /// 二つの答えが違えば、その場面の、違う所までの列と答え。
    pub(super) fn differences(lines: &str, sake: &Seen, linux: &Seen) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut scene: Vec<String> = Vec::new();
        let mut skipping = false;
        let mut answers = sake.out.lines();
        for (line, wanted) in lines.lines().zip(linux.out.lines()) {
            let answer = answers.next().unwrap_or("(無い)");
            if line == "@" {
                scene.clear();
                skipping = false;
            }
            scene.push(brief(&format!("{line} = {wanted}")));
            if answer != wanted && !skipping {
                wrong.push(format!("{}\n  sake は {}", scene.join("\n"), brief(answer)));
                skipping = true;
            }
        }
        if (&sake.end, &sake.err) != (&linux.end, &linux.err) {
            wrong.insert(0, format!("終わり方: sake は {:?}、Linux は {:?}", sake.end, linux.end));
        }
        wrong
    }
}

/// 同じ 2 文字が 8 回より多く続く所を、回数にした行 (違いを読むため)。
fn brief(line: &str) -> String {
    let mut text = String::new();
    let mut rest: Vec<char> = line.chars().collect();
    while let [a, b, ..] = rest[..] {
        let run = rest.chunks(2).take_while(|pair| **pair == [a, b]).count();
        if run > 8 {
            write!(text, "[{a}{b}×{run}]").unwrap();
            rest.drain(..run.saturating_mul(2));
        } else {
            text.push(a);
            rest.remove(0);
        }
    }
    text.extend(rest);
    text
}

/// 行に sync (番号 36) があるか。本物の Linux の sync は、CI ではビルドの出力を全部書き出すまで 20 秒以上返らない。
fn syncs_the_disk(lines: &str) -> bool {
    lines.lines().any(|line| line == "36")
}

#[test]
fn a_line_that_syncs_is_not_run_on_linux() {
    assert!(syncs_the_disk("@\n36\n"));
    assert!(!syncs_the_disk("@\n162 36 0\n360\n"));
}
