//! Windows 実機の照合を、記録の順に連続した組に分ける。窓や時計を測るので、一台では並べて動かせない。

use super::{BTreeSet, Choice, LIST, Repo};
use crate::jobs::shown;
use sake_guestbuild::guests::Guest;

/// 5 分のうち、起動・道具・ゲストのビルド・初めの入力に半分を残す。単位はミリ秒。
const ROOM: u64 = 150_000;
/// 同時実行の枠 20 のうち、同じ PR の lint・ビルド・実ホスト照合などに 7 以上残す。
const MOST: usize = 13;

/// CI 52639591297・52647896764・52646387998 の終了時刻の差から、繰り返し数秒以上かかったものの長い側を丸めた値。
/// 一覧の再検査を省いた 52660411546 で残りの 2424 件は計 320 秒。変わるのは組の切れ目だけで、照合するかは変えない。
fn cost(name: &str) -> u64 {
    let seconds: u64 = match name {
        "waveloop" => 100,
        "flashex" => 85,
        "pixfmt" | "dwfallmap" | "flashex2" => 80,
        "wasapiconvert" => 65,
        "dwfallsame" => 60,
        "dwjustset" => 50,
        "strfold7" => 45,
        "dinputformat" => 40,
        "menuradio" => 36,
        "msgbox" | "msgboxw" => 33,
        "wasapiflags" => 30,
        "mcipause" | "filetitlew" | "menubar" => 27,
        "dsodd" | "oncemarks" | "listtype" | "inputscan" => 24,
        "strfold4" | "strfold6" | "d3d8full" | "graphevent" => 21,
        "strfold5" | "d3d8flip" | "filetimes" | "winwait" | "xaudiomix" | "inputstate" | "xaudiofx" => 18,
        "sleepgrid" | "mmevent" | "strfold3" | "mciwave" | "mciset" | "gl2buffer" => 15,
        "nchit" | "loadpairs" => 12,
        "ddfull" | "waveopen" | "strfold2" | "dinputdata" | "mcistop" | "chgkinds" | "graphmidi" | "dinput5" | "dinput5data" |
        "winstream" | "winselect" | "oncepairs" | "dlgspy" | "soundmods" | "loadgl" | "loadglu" | "loaddx" | "tpwork" |
        "xaudiotail" | "xaudiotone" | "hungwin" | "flashmore" | "xaudiorel" => 10,
        "input" | "ddwindow" | "ddprimary" | "locks" | "tickcount" | "shellrun" | "wizbar" | "strfold1" | "ddclipfree" |
        "dinputfg" | "dinputscan" | "waitcycle" | "mcivideo" | "pathwarm" | "delaymods" | "winaddr" | "winudprules" | "rawmsg" |
        "ctlinput" | "commods" | "deedmods" | "pool" | "tpio" | "xaudiofmix" | "npopen" | "npstate" | "sendwait" |
        "menupopup" | "heaplock" | "flashoff" => 6,
        "audio" | "gui" | "gdiplist" | "capture" | "showbar" | "strkind" | "localeform" | "syncex" | "dinputnotify" |
        "d3d9query" | "comboface" | "secmany" | "richja" | "widedbcs" | "strikes" | "wtsquery" | "trackcc" | "loadcdlg" |
        "winoutside" | "spimods" | "loadd2d" | "loadd3d10" | "tptimer" | "dwcollect" | "loadaudio" | "xaudioadpcm" | "xaudioadplay" |
        "xaudiocb" | "xaudioset" | "xaudiofilt" | "xaudiofilter" | "xaudiofiltail" | "xaudiobustail" | "xaudiosub" | "xaudiosrc" | "pipe" |
        "loadnet" | "scrollmsg" | "timekeep" | "webhost" | "webclose" | "wicmods" | "destroynest" | "dxginotify" | "d3d10mt" |
        "wininethandles" => 4,
        _ => return 130,
    };
    seconds.saturating_mul(1000)
}

/// 一覧の順を保って、一組に収まるだけ詰める。同じ上限ならこの分け方の組数が最も少ない。
fn divide<'a>(names: &[&'a str], room: u64) -> Vec<Vec<&'a str>> {
    let mut groups = Vec::new();
    let mut current = Vec::new();
    let mut used = 0_u64;
    // プロパティシートの一連の操作を切らない。途中の sheetcancel から始めると、最初のページだけに WM_UPDATEUISTATE が余分に届く。
    let same_sheet = |left: &&str, right: &&str| left.starts_with("sheet") && right.starts_with("sheet");
    for batch in names.chunk_by(same_sheet) {
        let next = batch.iter().map(|name| cost(name)).fold(0_u64, u64::saturating_add);
        if !current.is_empty() && used.saturating_add(next) > room {
            groups.push(std::mem::take(&mut current));
            used = 0;
        }
        current.extend_from_slice(batch);
        used = used.saturating_add(next);
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// 枠に収まらなければ、収まる最小の時間まで一組の上限を上げる。
fn bounded<'a>(names: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut low = ROOM;
    let mut high = names.iter().map(|name| cost(name)).fold(0_u64, u64::saturating_add);
    while low < high {
        let mid = low.midpoint(high);
        if divide(names, mid).len() > MOST {
            low = mid.saturating_add(1);
        } else {
            high = mid;
        }
    }
    divide(names, low)
}

#[derive(serde::Deserialize)]
struct List {
    guest: Vec<Guest>,
}

#[derive(serde::Serialize)]
struct Group {
    suffix: String,
    chosen: String,
}

/// CI の matrix.include。少数なら一組のまま。毎朝と main では全件の実行順と、次へ残す完全なキャッシュを保つ。
///
/// # Errors
///
/// 一覧を読めないか、選んだ名前が無いか、組の一覧を書けない。
pub fn matrix(choice: &Choice<BTreeSet<String>>, repo: &Repo, pull_request: bool) -> Result<String, String> {
    let one = || vec![Group { suffix: String::new(), chosen: shown(choice) }];
    let small = matches!(choice, Choice::Some(names) if names.iter().map(|name| cost(name)).fold(0_u64, u64::saturating_add) <= ROOM);
    let groups = if pull_request && !small {
        let list: List = toml::from_str(repo.text(LIST)).map_err(|error| format!("{LIST}: {error}"))?;
        let selected = |guest: &&Guest| guest.golden && match choice {
            Choice::All => true,
            Choice::Some(names) => names.contains(&guest.name),
        };
        // 互換パックを入れて動かすものは、native-guest と同じく最後にまとめる。
        let (plain, compat): (Vec<_>, Vec<_>) = list.guest.iter().filter(selected).partition(|guest| !guest.compat);
        let names: Vec<_> = plain.into_iter().chain(compat).map(|guest| guest.name.as_str()).collect();
        if matches!(choice, Choice::Some(chosen) if chosen.len() != names.len()) {
            return Err(format!("{LIST} に実機の照合で選んだ名前が無い"));
        }
        let parts = bounded(&names);
        if parts.len() <= 1 {
            one()
        } else {
            // 全件の一部では、元の全件と同じく一度でも違えば失敗。変更による抜き取りだけは従来どおり直前のゲストも動かして確かめ直す。
            let prefix = if matches!(choice, Choice::All) { "--part " } else { "" };
            parts.iter().zip(1..).map(|(part, number)| Group { suffix: format!(" ({number})"), chosen: format!("{prefix}{}", part.join(" ")) }).collect()
        }
    } else {
        one()
    };
    serde_json::to_string(&groups).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::repo;

    fn grouped(choice: &Choice<BTreeSet<String>>, pr: bool) -> Vec<serde_json::Value> {
        let sources = repo(&[(LIST, include_str!("../../../../guest/guests.toml"))]);
        serde_json::from_str(&matrix(choice, &sources, pr).unwrap()).unwrap()
    }

    #[test]
    fn every_record_is_checked_once_in_native_order() {
        let groups = grouped(&Choice::All, true);
        assert!((2..=MOST).contains(&groups.len()));
        let list: List = toml::from_str(include_str!("../../../../guest/guests.toml")).unwrap();
        let mut expected: Vec<_> = list.guest.iter().filter(|guest| guest.golden).collect();
        expected.sort_by_key(|guest| guest.compat);
        let mut actual = Vec::new();
        for (group, number) in groups.iter().zip(1..) {
            assert_eq!(group["suffix"], format!(" ({number})"));
            let names = group["chosen"].as_str().unwrap().strip_prefix("--part ").unwrap();
            assert!(!names.is_empty());
            actual.extend(names.split_whitespace());
        }
        assert_eq!(actual, expected.iter().map(|guest| guest.name.as_str()).collect::<Vec<_>>());
        let first = groups.first().unwrap()["chosen"].as_str().unwrap();
        assert!(first.contains("input gui"));
        assert_eq!(grouped(&Choice::All, false), [serde_json::json!({"suffix":"", "chosen":"ALL"})]);
    }

    #[test]
    fn a_property_sheet_keeps_its_previous_pages() {
        let names = ["first", "sheetwide", "sheetcancel", "sheetone", "last"];
        let room = cost("first").saturating_mul(3);
        assert_eq!(divide(&names, room), [vec!["first"], vec!["sheetwide", "sheetcancel", "sheetone"], vec!["last"]]);
    }

    #[test]
    fn small_changes_stay_together_and_long_waits_are_split() {
        let selected = |names: &[&str]| Choice::Some(names.iter().map(|name| (*name).to_owned()).collect());
        assert_eq!(grouped(&selected(&["input","gui"]), true), [serde_json::json!({"suffix":"", "chosen":"gui input"})]);
        let long = grouped(&selected(&["flashex2", "flashex"]), true);
        assert_eq!(long, [serde_json::json!({"suffix":" (1)", "chosen":"flashex"}),serde_json::json!({"suffix":" (2)", "chosen":"flashex2"})]);
        assert_eq!(bounded(&["waveloop"; 50]).iter().map(Vec::len).sum::<usize>(), 50);
        assert!(bounded(&["waveloop"; 50]).len() <= MOST);
    }
}
