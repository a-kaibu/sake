//! InitCommonControlsEx の決め方 (`decide`) の全ての大きさ・種類・登録済みの種類についての性質。ゲストのメモリの
//! 読み書きと Windows 実機との照合は guest/commctl.c の縦断試験。InitCommonControls は `decide` を呼ばず登録を変えない。

use super::{Asked, Decision, EARLY, LATER, REFUSED, SIZE, decide};

/// 範囲: InitCommonControlsEx の決め方 decide の全 u32 の大きさ・種類・登録済みの種類。拒否・未測定・登録後の集合と 0x582 を残すかを確かめる。ゲストのメモリの読み書きを除く。
#[kani::proof]
#[kani::unwind(1)]
fn comctl_init_decision() {
    let (size, classes, registered): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match decide(Asked { size, classes }, registered) {
        Decision::Refuse => assert!(size != SIZE || classes & REFUSED != 0),
        Decision::Unmeasured => {
            assert!(size == SIZE && classes & REFUSED == 0);
            assert!(registered & classes & LATER != 0);
        }
        Decision::Register { registered: after, again } => {
            assert!(size == SIZE && classes & REFUSED == 0 && registered & classes & LATER == 0);
            assert_eq!(after, registered | classes);
            assert_eq!(again, registered & classes & EARLY != 0);
            // 登録した種類は減らない。
            assert_eq!(after & registered, registered);
        }
    }
}
