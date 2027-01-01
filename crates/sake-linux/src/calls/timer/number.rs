//! タイマーのシステムコールと、その番号。

use crate::calls::time::Shape;

/// タイマーのシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerCall {
    /// alarm。
    Alarm,
    /// getitimer。
    GetInterval,
    /// setitimer。
    SetInterval,
    /// timer_create。
    Create,
    /// timer_settime と timer_settime64。時刻の欄の形。
    Set(Shape),
    /// timer_gettime と timer_gettime64。時刻の欄の形。
    Get(Shape),
    /// timer_getoverrun。
    Overrun,
    /// timer_delete。
    Delete,
    /// timerfd_create。
    DescriptorCreate,
    /// timerfd_settime と timerfd_settime64。時刻の欄の形。
    DescriptorSet(Shape),
    /// timerfd_gettime と timerfd_gettime64。時刻の欄の形。
    DescriptorGet(Shape),
}

impl TimerCall {
    /// i386 の番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: タイマーのシステムコールの番号でなければ `None`
    /// - 後: i386 の番号 `number` のシステムコール @test(timers_ring_like_linux) @test(processes_behave_like_linux)
    pub(in crate::calls) const fn i386(number: u32) -> Option<TimerCall> {
        Some(match number {
            27 => TimerCall::Alarm,
            104 => TimerCall::SetInterval,
            105 => TimerCall::GetInterval,
            259 => TimerCall::Create,
            260 => TimerCall::Set(Shape::Long),
            261 => TimerCall::Get(Shape::Long),
            262 => TimerCall::Overrun,
            263 => TimerCall::Delete,
            322 => TimerCall::DescriptorCreate,
            325 => TimerCall::DescriptorSet(Shape::Long),
            326 => TimerCall::DescriptorGet(Shape::Long),
            410 => TimerCall::DescriptorGet(Shape::Wide),
            411 => TimerCall::DescriptorSet(Shape::Wide),
            408 => TimerCall::Get(Shape::Wide),
            409 => TimerCall::Set(Shape::Wide),
            _ => return None,
        })
    }

    /// x86-64 の番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: タイマーのシステムコールの番号でなければ `None`
    /// - 後: x86-64 の番号 `number` のシステムコール @test(sake-linux::files x86_64_timers_match_linux)
    pub(in crate::calls) const fn x64(number: u32) -> Option<TimerCall> {
        Some(match number {
            36 => TimerCall::GetInterval,
            37 => TimerCall::Alarm,
            38 => TimerCall::SetInterval,
            222 => TimerCall::Create,
            223 => TimerCall::Set(Shape::Long),
            224 => TimerCall::Get(Shape::Long),
            225 => TimerCall::Overrun,
            226 => TimerCall::Delete,
            283 => TimerCall::DescriptorCreate,
            286 => TimerCall::DescriptorSet(Shape::Long),
            287 => TimerCall::DescriptorGet(Shape::Long),
            _ => return None,
        })
    }

    /// Arm64 の番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: タイマーのシステムコールの番号でなければ `None`
    /// - 後: Arm64 の番号 `number` のシステムコール @test(sake-linux::arm64 arm64::programs_end_like_linux)
    pub(in crate::calls) const fn arm64(number: u32) -> Option<TimerCall> {
        Some(match number {
            85 => TimerCall::DescriptorCreate,
            86 => TimerCall::DescriptorSet(Shape::Long),
            87 => TimerCall::DescriptorGet(Shape::Long),
            102 => TimerCall::GetInterval,
            103 => TimerCall::SetInterval,
            107 => TimerCall::Create,
            108 => TimerCall::Get(Shape::Long),
            109 => TimerCall::Overrun,
            110 => TimerCall::Set(Shape::Long),
            111 => TimerCall::Delete,
            _ => return None,
        })
    }
}
