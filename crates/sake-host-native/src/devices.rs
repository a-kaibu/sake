//! 時計・画面・入力・標準出力。

use super::*;

impl Clock for NativeHost {
    /// # 契約
    /// - 後: 実時間なら作ってからの実時間 (u64 のナノ秒の上限で止まる)、仮想なら仮想の時刻 @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    fn now(&mut self) -> Instant {
        self.elapsed()
    }

    /// # 契約
    /// - 後: 仮想の時刻なら [`WallClock::FIXED`] に仮想の時刻を 100 ナノ秒の単位で足した壁時計。実時間なら今の UTC の FILETIME (1970 年より前と表せないほど先は端に寄せる) と、ホストの時間帯の Bias (UTC - 地方時の分) @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(the_command_records_replays_and_minimizes_a_native_run)
    fn wall(&mut self) -> WallClock {
        if let Time::Virtual(time) = self.time {
            return time.wall();
        }
        let since = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(elapsed) => elapsed,
            Err(_) => std::time::Duration::ZERO,
        };
        let local_minus_utc = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds();
        WallClock::from_unix_time(since, local_minus_utc.saturating_neg() / 60)
    }

    /// # 契約
    /// - 後: 仮想の時刻なら、時刻を `at` と今の遅くない方にする (待たない)。実時間なら、`at` が今より先ならその時刻まで実時間で眠る @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn sleep_until(&mut self, at: Instant) {
        if let Time::Virtual(time) = self.time {
            self.time = Time::Virtual(time.slept(at));
            return;
        }
        let now = self.elapsed();
        if at > now {
            std::thread::sleep(std::time::Duration::from_nanos(at.nanos().saturating_sub(now.nanos())));
        }
    }

    /// # 契約
    /// - 後: 仮想の時刻なら [`VirtualTime::worked`] だけ進める。実時間なら何もしない (実ホストは命令の数で止めない) @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(the_command_records_replays_and_minimizes_a_native_run)
    fn ran(&mut self, work: Work) {
        if let Time::Virtual(time) = self.time {
            self.time = Time::Virtual(time.worked(work));
        }
    }
}

impl Screen for NativeHost {
    // コマンドの実ホストは画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの
    // 振る舞いは変わらない (画面を受け取るのは公開の接続 sake::session::Session の出力)。
    /// # 契約
    /// - 後: ベンチの駆動があればクライアントの左上を、場面の台本の駆動があれば画面を伝え、他は捨てる (端末の実ホストには画面が無い) @test(the_command_records_replays_and_minimizes_a_native_run) @test(the_native_host_plays_a_program_until_it_ends)
    fn frame(&mut self, frame: Frame) {
        match &mut self.device {
            Device::Bench(driver) => driver.frame(&frame),
            Device::Scenes(scenes) => scenes.frame(frame),
            Device::Absent | Device::Script(_) => {}
        }
    }

    // ベンチの駆動はクライアントの左上だけを要るので、枠を伝えるのは場面の台本の駆動だけ。
    /// # 契約
    /// - 後: 場面の台本の駆動があれば枠を伝え、他は捨てる @test(the_native_host_plays_a_program_until_it_ends)
    fn border(&mut self, border: Border) {
        match &mut self.device {
            Device::Scenes(scenes) => scenes.border(border),
            Device::Bench(_) | Device::Absent | Device::Script(_) => {}
        }
    }
}

impl Input for NativeHost {
    // コマンドの実ホストの入力の機器はベンチの駆動と時刻を決めた台本と場面の台本だけ (他の入力は公開の接続 sake::session::Session::input で渡す)。
    /// # 契約
    /// - 拒む: 入力の機器が無いか、時刻 `now` までに届く入力が無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 入力の機器の、時刻 `now` までに届く一番早い出来事 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host) @test(a_script_delivers_its_inputs_at_their_times)
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        match &mut self.device {
            Device::Absent => None,
            Device::Bench(driver) => driver.input(now),
            Device::Script(script) => script.take(now),
            Device::Scenes(scenes) => scenes.input(now),
        }
    }

    /// # 契約
    /// - 拒む: 入力の機器が無いか、これから届く入力が無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 入力の機器の次の出来事の時刻 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host) @test(a_script_delivers_its_inputs_at_their_times)
    fn next_input(&mut self) -> Option<Instant> {
        match &self.device {
            Device::Absent => None,
            Device::Bench(driver) => driver.next_input(),
            Device::Script(script) => script.next_due(),
            Device::Scenes(scenes) => scenes.next_input(),
        }
    }
}

impl Console for NativeHost {
    /// # 契約
    /// - 拒む: 標準出力か標準エラーへ書けなければその失敗 @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 全て書いて流し出し、ベンチの駆動があれば標準出力の文字を読ませた @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 失敗: 変えうる self.device — ベンチの駆動に標準出力の文字を読ませた後で書き込みが失敗しうる。標準出力か標準エラーには一部が出ていることがある @test(the_command_records_replays_and_minimizes_a_native_run)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        let now = self.elapsed();
        if matches!(stream, Stream::Out)
            && let Some(bench) = self.device.bench()
        {
            bench.write(now, bytes);
        }
        if matches!(stream, Stream::Out)
            && let Some(pipe) = &self.sink
        {
            return Ok(pipe.borrow_mut().push(bytes));
        }
        let to = match stream {
            Stream::Out => self.output,
            Stream::Err => Stream::Err,
        };
        let result = match to {
            Stream::Out => {
                let mut out = io::stdout().lock();
                out.write_all(bytes).and_then(|()| out.flush())
            }
            Stream::Err => {
                let mut err = io::stderr().lock();
                err.write_all(bytes).and_then(|()| err.flush())
            }
        };
        written(result)
    }
}

/// 標準出力か標準エラーへ書いた結果。読み手の閉じたパイプは失敗ではない。
///
/// # 契約
/// - 後: 書けたら [`Written::All`]、パイプが閉じていれば [`Written::Unread`]、他の失敗はその失敗 @test(a_closed_pipe_is_not_a_failure)
pub(super) fn written(result: io::Result<()>) -> Result<Written, StorageError> {
    match result {
        Ok(()) => Ok(Written::All),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(Written::Unread),
        Err(error) => Err(storage_error(&error)),
    }
}

impl Resume for NativeHost {
    /// # 契約
    /// - 後: 時計は `at` から進み (仮想なら `at` を指し)、識別は `after` より大きい @test(a_resumed_clock_goes_on_from_the_saved_time)
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId {
        self.time = match self.time {
            Time::Real { .. } => Time::Real { since: std::time::Instant::now(), from: at },
            Time::Virtual(_) => Time::Virtual(VirtualTime::ZERO.slept(at)),
        };
        self.runs.after(after)
    }
}

impl Control for NativeHost {
    /// # 契約
    /// - 後: 前に返したものと違う、1 から順の実行の識別 @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    /// # 契約
    /// - 後: ベンチの駆動が台本の終わり (`BENCH-END`) を読んだか、場面の台本が終わったら止める。他は止めない @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(the_command_ends_a_bench_run_at_its_end_line)
    fn halted(&mut self) -> bool {
        match &self.device {
            Device::Bench(driver) => driver.ended(),
            Device::Scenes(scenes) => scenes.ended(),
            Device::Absent | Device::Script(_) => false,
        }
    }
}

/// 実時間の長さを kome の長さへ直す (試験と CLI の指定に使う)。
///
/// # 契約
/// - 後: `count` ミリ秒の長さ (u64 のナノ秒の上限で止まる) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
#[must_use]
pub const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}
