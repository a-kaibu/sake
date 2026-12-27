//! ゲストの記録に、源が WIC の場所を超えて書く呼び出しが無い検査。
//!
//! 渡された段の幅より広い矩形を写すと Windows の側のヒープが壊れ、後の別の呼び出しで時々落ちる (wicguestpal は CI の
//! Windows で 0xc0000374 になった)。ゲストの源は、その呼び出しに `,temp,overrun` と書く。

use crate::{Repo, Report};

/// ゲストの源が書く印。
const MARK: &str = ",temp,overrun";

/// 記録に印が無い。
pub(crate) fn guest_overrun(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".golden") {
        for (line, content) in crate::numbered(text) {
            if content.contains(MARK) {
                report.add(path, line, "源が WIC の場所より広い矩形を写した記録 (Windows のヒープが壊れて時々落ちる)。ゲストからこの組を外す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_copy_wider_than_its_buffer_is_found() {
        let golden = "copy:0,0,13,1,16,16,temp\r\ncopy:0,0,13,1,8,8,temp,overrun\r\n";
        assert_eq!(found("guest-overrun", &[("guest/a.golden", golden)]), ["guest/a.golden:2"]);
    }
}
