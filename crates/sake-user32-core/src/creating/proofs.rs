use super::{After, CreateStep, SizeMove, after};

/// メッセージは同じものに戻らず、作成を終えるのは WM_CREATE か WM_MOVE の後だけ。
#[kani::proof]
fn user_create_order() {
    let step = match kani::any::<u8>() % 6 {
        0 => CreateStep::MinMax,
        1 => CreateStep::NcCreate,
        2 => CreateStep::NcCalcSize,
        3 => CreateStep::Create,
        4 => CreateStep::Size,
        _ => CreateStep::Move,
    };
    let size_move = if kani::any() { SizeMove::Sent } else { SizeMove::Pending };
    let result: u32 = kani::any();
    match after(step, result, size_move) {
        After::Send(next) => assert!(next as u8 > step as u8),
        After::Refused => assert!(step == CreateStep::NcCreate && result == 0 || step == CreateStep::Create && result == u32::MAX),
        After::Finished => assert!(step == CreateStep::Move || step == CreateStep::Create && size_move == SizeMove::Pending),
    }
}
