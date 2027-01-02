//! ハードウェアのブレークポイントと監視点の場面 (guest/linux/watchpoint.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{Seen, agrees_across_turns, place};

/// 場面の名前。
pub(super) const SCENES: [&str; 8] = ["registers", "execute", "watch", "repeat", "stepping", "inherited", "execution", "detached"];

/// この機械の CPU で答えの替わる所を外す。AMD の CPU は、`rep` の繰り返しの途中で当たったデータの監視点の、二度目の停止で
/// resume flag を立てない (GitHub の実行機で測った)。sake の CPU は Intel を名乗り、Intel の CPU と同じく立てる。
pub(super) fn on_this_cpu(scene: &str, mut seen: Seen) -> Seen {
    if scene == "repeat" && std::fs::read_to_string("/proc/cpuinfo").is_ok_and(|cpu| cpu.contains("AuthenticAMD")) {
        seen.out = without_second_flag(&seen.out);
    }
    seen
}

/// 二度目の `resume flag` の行の値を伏せる。
fn without_second_flag(out: &str) -> String {
    let second = out.match_indices("resume flag ").nth(1).map(|(at, name)| at.saturating_add(name.len()));
    out.char_indices().map(|(at, letter)| if Some(at) == second { '-' } else { letter }).collect()
}

#[test]
fn the_second_resume_flag_alone_is_hidden() {
    let out = "resume flag 1\nleft 21\nresume flag 0\nleft 4\n";
    assert_eq!(without_second_flag(out), "resume flag 1\nleft 21\nresume flag -\nleft 4\n");
}

#[test]
fn watchpoints_behave_like_linux() {
    let guest = place(linux::WATCHPOINT).unwrap();
    for scene in SCENES {
        guest.compare_shaped(&[scene], &[], |seen| on_this_cpu(scene, seen)).unwrap();
    }
}

/// 順番をどこで替えても、同じ答えになる。
#[test]
fn watchpoints_do_not_depend_on_where_the_turns_change() {
    let guest = place(linux::WATCHPOINT).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
