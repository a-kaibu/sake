//! `NSTimer` と `NSRunLoop` のメソッドの表。

use super::{Assembly, Method, Methods, TimerMethod, methods};

/// `assembly` にメソッドの呼び口を置いて、タイマー、タイマーのクラス、実行ループ、実行ループのクラスの表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 4] {
    let timer = methods([
        (b"isValid", assembly.ask(Method::Timer(TimerMethod::IsValid))),
        (b"timeInterval", assembly.ask(Method::Timer(TimerMethod::Interval))),
        (b"userInfo", assembly.ask(Method::Timer(TimerMethod::UserInfo))),
        (b"invalidate", assembly.ask(Method::Timer(TimerMethod::Invalidate))),
    ]);
    let timer_class = methods([
        (b"timerWithTimeInterval:target:selector:userInfo:repeats:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Make))),
        (b"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Schedule))),
    ]);
    let run_loop = methods([(b"addTimer:forMode:", assembly.ask_with_fourth(Method::Timer(TimerMethod::Add)))]);
    let main_loop = assembly.ask(Method::Timer(TimerMethod::MainLoop));
    let run_loop_class = methods([(b"mainRunLoop", main_loop), (b"currentRunLoop", main_loop)]);
    [timer, timer_class, run_loop, run_loop_class]
}
