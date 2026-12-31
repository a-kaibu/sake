//! プロセスのセッションの性質。

use super::calls::Processes;
use super::{CONSOLE, SERVICES};

/// どの番号でも、下位 2 ビットは答えを変えず、0 番は無い。
#[kani::proof]
#[kani::unwind(3)]
fn session_of_processes() {
    let running: [u32; 1] = [kani::any::<u32>() & !3];
    let id: u32 = kani::any();
    let processes = Processes(&running);
    let session = processes.session_of(id);
    assert!(session == processes.session_of(id | 3));
    assert!(id >= 4 || session.is_none());
    assert!(session != Some(CONSOLE) || id & !3 == running[0]);
    assert!(session != Some(SERVICES) || id & !3 == 4 || id & !3 == 0x64);
}
