//! CI の Windows のジョブが、選んだゲストを確かめるために実機で動かすゲストの選び方。

/// 選ぶ前のゲスト (一覧の golden のあるもの)。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Candidate<'a> {
    /// guest/<名前>.c の名前。
    pub name: &'a str,
    /// 窓か入力を扱えるゲストか ([`uses_the_desktop`])。
    pub desktop: bool,
}

/// user32 の名前 (ゲストが link しても LoadLibrary で読んでも、実行ファイルにこの名前が入る)。
const USER32: &[u8] = b"user32";

/// 実行ファイル `exe` が窓か入力を扱えるか。前のゲストの窓と入力は、後のゲストが前面を取れるかを決める。
#[must_use]
pub fn uses_the_desktop(exe: &[u8]) -> bool {
    exe.windows(USER32.len()).any(|bytes| bytes.eq_ignore_ascii_case(USER32))
}

/// 一覧で初めて入力を送るゲストと、その次に送るゲスト。Windows は、最後の入力を受けたプロセスでなければ前面を取らせない。押したキーは
/// 切り替わりの状態 (GetKeyState の下位のビット) を session に残し、二つがどちらも動いた後の状態が `keyboard` の記録に出る。
pub const FIRST_INPUTS: [&str; 2] = ["input", "gui"];

/// 分けた全件照合で組の初めのマウス位置を作る。SetCursorPos や SendInput で最後に位置を決めたゲストを、初めの二つに続けて動かす。
/// 例えば raiseback は (5, 5) に置く。gui の残す (220, 190) のままでは minimize の窓に WM_MOUSEMOVE が届く。
pub fn initial_input<'a>(names: impl Iterator<Item = &'a str>, first: Option<&str>) -> Vec<&'a str> {
    let mut inputs = FIRST_INPUTS.to_vec();
    if let Some(first) = first {
        // 全件では入力より先に Direct3D・DirectDraw・窓・音声を使い始める。まっさらなデスクトップでも同じ順で初期化する。
        let mut before = names.take_while(|name| *name != first);
        let mut start: Vec<_> = before.by_ref().take_while(|name| !FIRST_INPUTS.contains(name)).collect();
        start.append(&mut inputs);
        let moves = |name: &&str| matches!(*name,
            "ddwindow" | "nchit" | "sdlwindow" | "track" | "capture" | "oncedraw" | "dinputformat" | "dinputdata" | "dinputproperty" | "dinputnotify" |
            "dxutwin" | "d3d8full" | "comboface" | "sfxpress" | "richja" | "ownedform" | "dinputwheel" | "dinput5" | "dinput5data" | "rawbuffer" | "rawmsg" |
            "ctlinput" | "dlgspy" | "movequiet" | "reframeshown" | "formshow" | "formstay" | "formbare" | "inputstate" | "inputscan" | "inputextra" |
            "enumthread" | "raiseback" | "dlgstart" | "menupopup" | "menubar" | "tabinput" | "flashw" | "listdrag"
        );
        start.extend(before.filter(moves).last());
        return start;
    }
    inputs
}

/// IME の状態の窓を出す設定 (SPI_GETSHOWIMEUI)。
///
/// 切れていないと、フォーカスの移りで WM_IME_NOTIFY (IMN_OPENSTATUSWINDOW と IMN_CLOSESTATUSWINDOW) が届き、最後のエラーも変わる。CI の
/// Windows は、初めの窓のゲストを動かした後のどこかで、自分でこの設定を切る。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ime {
    /// 出す。
    Shown,
    /// 出さない。
    Hidden,
}

impl Ime {
    /// 一覧 `names` のゲスト `name` の記録を測ったときの設定。`spi` と `spi400` の記録はまだ出す設定で、`spi400` より後のゲストは出さない設定で
    /// 測った。CI の sdlwindow は spi より前にあっても状態の窓が消えた後の記録 (guest/windows-2025/sdlwindow.diff)。
    pub fn of<'a>(name: &str, mut names: impl Iterator<Item = &'a str>, windows_2025: bool) -> Option<Self> {
        if windows_2025 && name == "sdlwindow" {
            return Some(Self::Hidden);
        }
        if matches!(name, "spi" | "spi400") {
            return Some(Self::Shown);
        }
        names.any(|earlier| earlier == "spi400");
        names.any(|later| later == name).then_some(Self::Hidden)
    }
}

/// 選んだ窓か入力を扱うゲストの前に、何を動かすか。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Before {
    /// 何も動かさない (sake の実ホストは、前の実行の窓と入力を知らない)。
    Nothing,
    /// 初めて入力を送るゲスト ([`FIRST_INPUTS`]) だけ。ほとんどのゲストはこれで記録と同じ状態になる。
    Input,
    /// 一覧で前にある窓か入力を扱うゲストの全て。記録を測ったときと同じ状態になる。
    All,
}

/// 確かめ直すときに、違ったゲストの前に動かす一覧の数。
pub const REACH: usize = 200;

/// `again` を確かめ直すために動かすゲスト (一覧の順): それぞれと、一覧でその直前の [`REACH`] 個。前のゲストの残す状態は近いものほど出力に出る。
/// 一覧の初めから全て動かすと 14 分かかり、PR の CI の時間が持たない (一覧の全ては毎朝の実行が順に動かす)。
#[must_use]
pub fn recheck_set<'a>(names: &[&'a str], again: &[&str]) -> Vec<&'a str> {
    let at: Vec<usize> = names.iter().enumerate().filter(|(_, name)| again.contains(name)).map(|(at, _)| at).collect();
    let near = |index: usize| at.iter().any(|&chosen| chosen.checked_sub(index).is_some_and(|back| back <= REACH));
    names.iter().enumerate().filter(|&(index, _)| near(index)).map(|(_, name)| *name).collect()
}

/// `chosen` を確かめるのに要るかもしれないゲスト (一覧の順の `names` のうち、[`native_run`] へ渡す前に作っておくもの)。
#[must_use]
pub fn needed<'a>(names: &[&'a str], chosen: &[&str], before: Before) -> Vec<&'a str> {
    let last = names.iter().rposition(|name| chosen.contains(name));
    let earlier = |at: usize, name: &str| match before {
        Before::Nothing => false,
        Before::Input => FIRST_INPUTS.contains(&name),
        Before::All => last.is_some_and(|last| at < last),
    };
    let mut found = Vec::new();
    for (at, name) in names.iter().enumerate() {
        if chosen.contains(name) || earlier(at, name) {
            found.push(*name);
        }
    }
    found
}

/// `chosen` を確かめるために Windows 実機で動かすゲスト (`guests` の順)。窓か入力を扱うゲストを選べば、一覧でその前にある窓か入力を
/// 扱うゲストのうち `before` のものも選ぶ。
#[must_use]
pub fn native_run<'a>(guests: &[Candidate<'a>], chosen: &[&str], before: Before) -> Vec<&'a str> {
    let last = guests.iter().rposition(|guest| guest.desktop && chosen.contains(&guest.name)).unwrap_or(0);
    let prepares = |guest: &Candidate<'_>| match before {
        Before::Nothing => false,
        Before::Input => FIRST_INPUTS.contains(&guest.name),
        Before::All => true,
    };
    let mut run = Vec::new();
    for (at, guest) in guests.iter().enumerate() {
        if chosen.contains(&guest.name) || (guest.desktop && at < last && prepares(guest)) {
            run.push(guest.name);
        }
    }
    run
}

#[cfg(test)]
mod tests {
    use super::{Before, Candidate, Ime, REACH, native_run, needed, recheck_set, uses_the_desktop};

    const LIST: [Candidate<'_>; 6] = [
        Candidate { name: "input", desktop: true },
        Candidate { name: "gui", desktop: true },
        Candidate { name: "files", desktop: false },
        Candidate { name: "loaded", desktop: true },
        Candidate { name: "shown", desktop: true },
        Candidate { name: "after", desktop: true },
    ];

    /// 要るものだけを作って選んだ結果。全てを作って選んだ結果と同じでなければならない。
    fn names(chosen: &[&str], before: Before) -> Vec<&'static str> {
        let built = needed(&LIST.map(|guest| guest.name), chosen, before);
        let run = native_run(&LIST.into_iter().filter(|guest| built.contains(&guest.name)).collect::<Vec<_>>(), chosen, before);
        assert_eq!(run, native_run(&LIST, chosen, before));
        run
    }

    #[test]
    fn a_recheck_stays_within_reach_of_the_guests_that_differed() {
        let owned: Vec<String> = (0..REACH * 5).map(|at| format!("g{at}")).collect();
        let names: Vec<&str> = owned.iter().map(String::as_str).collect();
        assert_eq!(recheck_set(&names, &["g3"]), ["g0", "g1", "g2", "g3"]);
        let far = recheck_set(&names, &["g500", "g900"]);
        assert_eq!(far.len(), 2 * (REACH + 1));
        assert_eq!((far[0], far[REACH], far[REACH + 1], far[2 * REACH + 1]), ("g300", "g500", "g700", "g900"));
    }

    #[test]
    fn a_window_guest_runs_after_every_earlier_window_guest() {
        assert_eq!(names(&["shown"], Before::All), ["input", "gui", "loaded", "shown"]);
        assert_eq!(names(&["shown", "files"], Before::All), ["input", "gui", "files", "loaded", "shown"]);
        assert_eq!(names(&["input"], Before::All), ["input"]);
    }

    #[test]
    fn a_window_guest_first_runs_after_the_first_inputs_alone() {
        assert_eq!(names(&["shown"], Before::Input), ["input", "gui", "shown"]);
        assert_eq!(names(&["loaded", "after"], Before::Input), ["input", "gui", "loaded", "after"]);
        assert_eq!(names(&["input"], Before::Input), ["input"]);
    }

    #[test]
    fn on_sake_only_the_chosen_guests_run() {
        assert_eq!(names(&["shown", "files"], Before::Nothing), ["files", "shown"]);
    }

    #[test]
    fn a_guest_without_windows_runs_alone() {
        for before in [Before::Nothing, Before::Input, Before::All] {
            assert_eq!(names(&["files"], before), ["files"]);
            assert_eq!(names(&[], before), [""; 0]);
        }
    }

    #[test]
    fn the_last_cursor_move_before_the_part_runs_after_the_first_inputs() {
        let names = ["input", "gui", "capture", "raiseback", "dwlayobj", "minimize", "dlgstart"];
        let full = ["d3d7jump", "ddattach"].into_iter().chain(names);
        assert_eq!(super::initial_input(full, Some("dwlayobj")), ["d3d7jump", "ddattach", "input", "gui", "raiseback"]);
        assert_eq!(super::initial_input(names.into_iter(), Some("dwlayobj")), ["input", "gui", "raiseback"]);
        assert_eq!(super::initial_input(names.into_iter(), Some("raiseback")), ["input", "gui", "capture"]);
        assert_eq!(super::initial_input(names.into_iter(), Some("capture")), ["input", "gui"]);
        assert_eq!(super::initial_input(names.into_iter(), None), ["input", "gui"]);
    }

    #[test]
    fn the_guests_after_spi400_were_measured_without_the_ime_window() {
        let names = ["sdlwindow", "spi", "spi400"].into_iter();
        assert_eq!(Ime::of("sdlwindow", names.clone(), true), Some(Ime::Hidden));
        assert_eq!(Ime::of("sdlwindow", names, false), None);
        for (name, wanted) in [("spi", Some(Ime::Shown)), ("early", None), ("spi400", Some(Ime::Shown)), ("late", Some(Ime::Hidden))] {
            assert_eq!(Ime::of(name, ["spi", "early", "spi400", "late"].into_iter(), true), wanted, "{name}");
        }
    }

    #[test]
    fn the_desktop_is_found_by_the_name_of_its_dll() {
        assert!(uses_the_desktop(b"..USER32.dll.."));
        assert!(uses_the_desktop(b"..user32.dll.."));
        assert!(!uses_the_desktop(b"..KERNEL32.dll.."));
    }
}
