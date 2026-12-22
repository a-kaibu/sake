//! 規則 `once-position`: 音のバッファの位置は、繰り返しの再生で測る。
//!
//! 一度だけの再生 (Play の旗が 0) は、バッファの長さの時間で終わり、位置が 0 に戻る。機械がその間止まると、位置を読む前に
//! 鳴り終え、動いた位置を二度と読めない (guest/dsound.c の 100 ms のバッファが、CI の Windows で pos-advanced=0 になった)。
//!
//! guest の C の `((PLAY)...)(..., 0)` の後、`(STOPF)` か、旗が 0 でない Play までの間に、位置を読む `((GETPOS)...)` が無いことを、
//! ファイルの行の順で見る。

use crate::{Repo, Report, Rule};

/// IDirectSoundBuffer::Play の呼び出しの型。
const PLAY: &str = "((PLAY)";
/// IDirectSoundBuffer::Stop の呼び出しの型。
const STOP: &str = "((STOPF)";
/// IDirectSoundBuffer::GetCurrentPosition の呼び出しの型。
const POSITION: &str = "((GETPOS)";

/// 行 `line` の Play の呼び出しの旗。
fn flags(line: &str) -> Option<&str> {
    let (_, call) = line.split_once(PLAY)?;
    let (_, last) = call.rsplit_once(", ")?;
    last.split(')').next()
}

/// 位置を読む所は、一度だけの再生の間に無い。
fn once_position(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c") {
        let mut once = false;
        for (at, line) in text.lines().enumerate() {
            if let Some(flags) = flags(line) {
                once = flags == "0";
            } else if line.contains(STOP) {
                once = false;
            } else if once && line.contains(POSITION) {
                report.add(path, at.saturating_add(1), "一度だけの再生の間に位置を読む: 遅い機械では読む前に鳴り終えて 0 に戻る。先に Play の旗を DSBPLAY_LOOPING (1) にする");
            }
        }
    }
}

/// 規則 once-position と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "once-position",
    kind: crate::Kind::Structure,
    about: "音のバッファの位置 (GetCurrentPosition) は、一度だけの再生の間に読まず、繰り返しの再生 (DSBPLAY_LOOPING) か止めた後に読む (遅い機械では読む前に鳴り終える)",
    check: once_position,
    breaks: &[
        |repo| repo.edit("guest/dsound.c", |text| text.replacen("                ((PLAY)bv[12])(buf, 0, 0, 1);\n", "", 1)),
        |repo| repo.edit("guest/dsound.c", |text| text.replacen("                ((PLAY)bv[12])(buf, 0, 0, 1);\n", "                ((PLAY)bv[12])(buf, 0, 0, 0);\n", 1)),
    ],
};

#[cfg(test)]
mod tests {
    use super::flags;

    #[test]
    fn the_last_argument_of_play_is_its_flags() {
        assert_eq!(flags("    ((PLAY)bv[12])(buf, 0, 0, 1);"), Some("1"));
        assert_eq!(flags("    line(\"play-hr\", (DWORD)((PLAY)bv[12])(buf, 0, 0, 0));"), Some("0"));
        assert_eq!(flags("    line(\"a\", (DWORD)((PLAY)(*(void ***)nbuf)[12])(nbuf, 0, 0, 0));"), Some("0"));
        assert_eq!(flags("    result = ((PLAY)method(buffer, 12))(buffer, 0, 0, 1);"), Some("1"));
        assert_eq!(flags("    ((STOPF)bv[18])(buf);"), None);
    }
}
