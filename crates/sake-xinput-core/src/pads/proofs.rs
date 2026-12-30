//! つないだコントローラが無いときの答えの性質。Windows 実機との照合は guest/xinput.c・guest/xinputoff.c の縦断試験。

use super::{ANY_PAD, BAD_ARGUMENTS, EMPTY, NOT_CONNECTED, Reports, SUCCESS, Strokes, absent, stroke};

/// 正しい番号と引数だけが「つないでいない」になり、最後のエラーを変えるのは知らせているその答えだけ。
#[kani::proof]
#[kani::unwind(1)]
fn xinput_absent_answers() {
    let enable: u32 = kani::any();
    let reports = Reports::of(enable);
    assert_eq!(reports == Reports::Off, enable == 0);
    let (user, valid): (u32, bool) = (kani::any(), kani::any());
    let answer = absent(user, valid, reports);
    assert_eq!(answer.value == NOT_CONNECTED, valid && user <= 3);
    assert_eq!(answer.value == BAD_ARGUMENTS, !(valid && user <= 3));
    assert_eq!(answer.clears, answer.value == NOT_CONNECTED && enable != 0);
}

/// キーの列は、どの番号でも書く番号が尋ねた番号と同じで、書くのは 1.3 の 0 から 3 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn xinput_absent_strokes() {
    let (user, valid, enable): (u32, bool, u32) = (kani::any(), kani::any(), kani::any());
    let reports = Reports::of(enable);
    let version = if kani::any() { Strokes::Numbered } else { Strokes::Refused };
    let got = stroke(version, user, valid, reports);
    assert_eq!(got.user.is_some(), valid && user <= 3 && version == Strokes::Numbered);
    if let Some(number) = got.user {
        assert_eq!(u32::from(number), user);
        assert_eq!(got.verdict.value, SUCCESS);
    } else if valid && user == ANY_PAD {
        assert_eq!(got.verdict.value, EMPTY);
    } else {
        assert_eq!(got.verdict, absent(user, valid, reports));
    }
    assert_eq!(got.verdict.clears, enable != 0 && got.verdict.value != BAD_ARGUMENTS);
}
