//! 時計・画面・音・入力・標準出力。

use super::*;

impl Clock for FakeHost {
    /// # 契約
    /// - 後: 仮想の時刻 @test(the_fake_host_follows_the_model)
    fn now(&mut self) -> Instant {
        self.now
    }

    /// # 契約
    /// - 後: 振る舞いの時刻 0 の壁時計に、仮想の時刻を 100 ナノ秒の単位で足した壁時計 @test(the_fake_host_follows_the_model)
    fn wall(&mut self) -> WallClock {
        self.behavior.wall.at_virtual_time(self.now)
    }

    /// # 契約
    /// - 後: 仮想の時刻を `at` と今の遅くない方にする @test(the_fake_host_follows_the_model)
    fn sleep_until(&mut self, at: Instant) {
        self.now = self.now.max(at);
    }

    /// # 契約
    /// - 後: 命令の数を足し、仮想の時刻を一つの命令の時間の命令の数倍だけ (あふれれば進めずに) 進める。画素では進めない (この時計の進み方は試験が決める) @test(the_fake_host_follows_the_model)
    fn ran(&mut self, Work { steps, pixels: _ }: Work) {
        self.ran = self.ran.saturating_add(steps);
        let nanos = self.behavior.step_cost.nanos().saturating_mul(steps);
        self.now = self.now.checked_add(Duration::from_nanos(nanos)).unwrap_or(self.now);
    }
}

/// 一つの流れの列の容量 (秒)。
const RING_SECONDS: u32 = 2;

impl Screen for FakeHost {
    /// # 契約
    /// - 後: 画面を受けた出力の終わりに足す @test(the_fake_host_follows_the_model)
    fn frame(&mut self, frame: Frame) {
        self.outputs.push(Output::Frame(frame));
    }

    /// # 契約
    /// - 後: 枠を受けた出力の終わりに足す @test(the_fake_host_follows_the_model)
    fn border(&mut self, border: Border) {
        self.outputs.push(Output::Border(Box::new(border)));
    }
}

impl Speaker for FakeHost {
    /// # 契約
    /// - 後: 開けば 2 秒分の大きさの無音の列を作り (あれば作り直し)、鳴らせばその流れの列へ空きに収まる分を積み、音を受けた順の終わりに足す @test(the_fake_host_follows_the_model)
    fn sound(&mut self, sound: Sound) {
        match &sound {
            Sound::Open { stream, format } => {
                let bytes = format.rate.saturating_mul(u32::from(format.channels)).saturating_mul(u32::from(format.sample.bytes())).saturating_mul(RING_SECONDS);
                self.rings.insert(*stream, Ring::new(host_len(bytes), format.sample.silence()));
            }
            Sound::Play { stream, bytes, .. } => {
                if let Some(ring) = self.rings.get_mut(stream) {
                    ring.push(bytes);
                }
            }
            Sound::Music { .. } | Sound::Midi { .. } | Sound::Gain { .. } | Sound::Speed { .. } | Sound::Close { .. } | Sound::Volume { .. } | Sound::Loudness { .. } => {}
        }
        self.outputs.push(Output::Sound(sound));
    }
}

impl Browser for FakeHost {
    /// # 契約
    /// - 後: HTML の部品の変化を受けた出力の終わりに足す @test(the_fake_host_follows_the_model)
    fn page(&mut self, page: Page) {
        self.outputs.push(Output::Page(page));
    }
}

impl Console for FakeHost {
    /// # 契約
    /// - 後: 台本が失敗させなければ、標準出力か標準エラー出力の終わりに足す @test(the_fake_host_follows_the_model)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        self.scripted(Call::Console)?;
        match stream {
            Stream::Out => self.out.extend_from_slice(bytes),
            Stream::Err => self.err.extend_from_slice(bytes),
        }
        Ok(Written::All)
    }
}

impl Input for FakeHost {
    /// # 契約
    /// - 拒む: 届く時刻が `now` までの入力が無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 最も早い (同じなら先に足した) 入力を外して返す @test(the_fake_host_follows_the_model)
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.inputs.take(now)
    }

    /// # 契約
    /// - 拒む: 届けていない入力が無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 最も早い入力の届く時刻 @test(the_fake_host_follows_the_model)
    fn next_input(&mut self) -> Option<Instant> {
        self.inputs.next_due()
    }
}

impl Resume for FakeHost {
    /// # 契約
    /// - 後: 時計は `at` を指し、識別は `after` より大きい @test(sake::saves a_program_goes_on_in_another_host)
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId {
        self.now = at;
        self.runs.after(after)
    }
}

impl Control for FakeHost {
    /// # 契約
    /// - 後: 前に返したどれとも違う実行の識別 @test(the_fake_host_follows_the_model)
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    /// # 契約
    /// - 後: 実行を止める命令の数を指定し、その数まで実行していれば真 @test(the_fake_host_follows_the_model)
    fn halted(&mut self) -> bool {
        self.behavior.halt_after.is_some_and(|after| self.ran >= after)
    }
}
