//! 書く・返す長さの決め方 (`directory_answer`・`temp_answer`) の全ての入力についての性質。ゲストのメモリの読み書きと
//! Windows 実機との照合は guest/windir.c・guest/temppathw.c の縦断試験。

use super::directory_answer;
use super::temp::{Shape, TempText, temp_answer};

/// 名前の長さの上限 (Windows のパスの単位の上限)。
const MOST: u32 = 32_767;

/// 範囲: directory_answer の全 u32 の名前の長さと大きさ。終端まで入るときだけ書き、返す値は長さか終端込みの要る大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn directory_name_answer() {
    let (length, size): (u32, u32) = (kani::any(), kani::any());
    let (writes, returned) = directory_answer(length, size);
    // 終端の 0 まで入るときだけ書き、書いたら名前の長さ、書かなければ要る大きさ (終端込み) を返す。
    assert_eq!(writes, length < size);
    if writes {
        assert_eq!(returned, length);
    } else {
        assert_eq!(returned, length.saturating_add(1));
        assert!(returned >= size || length == u32::MAX);
    }
}

/// 全ての長さと大きさで、入れ物を超えて書かず、名前を書き切ったときだけ大きさより小さい値を返す。
#[kani::proof]
#[kani::unwind(1)]
fn temp_path_answers() {
    let raw = Shape { len: kani::any(), closed: kani::any() };
    let full = Shape { len: kani::any(), closed: kani::any() };
    let size: u32 = kani::any();
    kani::assume(raw.len <= MOST && full.len <= MOST);
    match temp_answer(raw, full, size) {
        Some((TempText::Ended, returned)) => assert!(returned < size && returned >= full.len && returned - full.len <= 1),
        Some((TempText::Bare, returned)) => assert!(!full.closed && full.len < size && returned > size),
        Some((TempText::Zeros, returned)) => assert!(raw.len >= size && returned > size),
        None => assert!(raw.len < size && full.len >= size),
    }
}
