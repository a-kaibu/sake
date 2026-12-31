//! 設定、窓の大きさ、流れの制御 (`ioctl` の中身)。

use super::{termios, Control, End, Flow, Pseudo, Queue, Termios, FLOW_KEYS, FLUSHED_INPUT, FLUSHED_OUTPUT, NO_FLOW_KEYS};

/// パケットの状態の `TIOCPKT_DOSTOP` の条件: `IXON` で、止める字が `^S`、再開する字が `^Q`。
fn flow_keys(settings: &Termios) -> bool {
    settings.input_has(termios::IXON) && settings.character(Control::Stop) == 19 && settings.character(Control::Start) == 17
}

impl Pseudo {
    /// 端末の設定。
    #[must_use]
    pub const fn termios(&self) -> &Termios {
        &self.termios
    }

    /// 設定を替える (`TCSETS`)。
    ///
    /// # 契約
    /// - 後: 行単位をやめると、打ちかけの行は読める @test(sake-tty-core pseudo::tests::controls_act_like_linux)
    pub fn set_termios(&mut self, settings: Termios) {
        let before = self.discipline.stopped();
        self.discipline.reconfigure(&self.termios, &settings);
        self.note_flow(before);
        match (flow_keys(&self.termios), flow_keys(&settings)) {
            (true, false) => self.note(NO_FLOW_KEYS, FLOW_KEYS),
            (false, true) => self.note(FLOW_KEYS, NO_FLOW_KEYS),
            (false, false) | (true, true) => {}
        }
        self.termios = settings;
    }

    /// 窓の大きさ (`struct winsize`)。
    #[must_use]
    pub const fn window(&self) -> [u8; 8] {
        self.window
    }

    /// 窓の大きさを替える。変わったら `true` (前面のプロセスグループに `SIGWINCH` を送る)。
    ///
    /// # 契約
    /// - 後: 同じ大きさなら `false` @test(sake-tty-core pseudo::tests::controls_act_like_linux)
    pub fn set_window(&mut self, window: [u8; 8]) -> bool {
        let changed = self.window != window;
        self.window = window;
        changed
    }

    /// `end` の排他の印 (`TIOCEXCL`・`TIOCNXCL`)。従属側の印があれば、特権の無い者は開けない。
    pub const fn set_exclusive(&mut self, end: End, exclusive: bool) {
        let [master, slave] = &mut self.exclusive;
        match end {
            End::Master => *master = exclusive,
            End::Slave => *slave = exclusive,
        }
    }

    /// `end` の排他の印 (`TIOCGEXCL`)。
    #[must_use]
    pub const fn exclusive(&self, end: End) -> bool {
        let [master, slave] = self.exclusive;
        match end {
            End::Master => master,
            End::Slave => slave,
        }
    }

    /// 従属側を開く錠 (`TIOCSPTLCK`)。
    pub const fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
    }

    /// 錠がかかっているか (`TIOCGPTLCK`)。
    #[must_use]
    pub const fn locked(&self) -> bool {
        self.locked
    }

    /// パケットモード (`TIOCPKT`)。
    pub const fn set_packet(&mut self, on: bool) {
        self.packet = match (on, self.packet) {
            (false, _) => None,
            (true, None) => Some(0),
            (true, Some(status)) => Some(status),
        };
    }

    /// パケットモードか (`TIOCGPKT`)。
    #[must_use]
    pub const fn packet(&self) -> bool {
        self.packet.is_some()
    }

    /// `end` の側から待ち行列を捨てる (`TCFLSH`)。従属側から出力を捨てても、元側に届いた分は残る。
    ///
    /// # 契約
    /// - 後: 従属側の入力は読んでいないもの、元側の入力は従属側の出力とこだま @test(sake-tty-core pseudo::tests::controls_act_like_linux)
    pub fn flush(&mut self, end: End, queue: Queue) {
        let (input, output) = match queue {
            Queue::Input => (true, false),
            Queue::Output => (false, true),
            Queue::Both => (true, true),
        };
        match end {
            End::Slave => {
                if input {
                    self.discipline.discard_input();
                    self.note(FLUSHED_INPUT, 0);
                }
                if output {
                    self.note(FLUSHED_OUTPUT, 0);
                }
            }
            End::Master => {
                if input {
                    self.discipline.discard_output();
                }
            }
        }
    }

    /// `end` の側の流れの制御 (`TCXONC`)。
    ///
    /// # 契約
    /// - 後: 従属側で止めると書けなくなり、元側で止めると打てなくなる @test(sake-tty-core pseudo::tests::controls_act_like_linux)
    pub fn flow(&mut self, end: End, flow: Flow) {
        let before = self.discipline.stopped();
        match (end, flow) {
            (End::Slave, Flow::Stop) => self.discipline.stopped = true,
            (End::Slave, Flow::Start) => self.discipline.stopped = false,
            (End::Master, Flow::Stop) => self.master_stopped = true,
            (End::Master, Flow::Start) => self.master_stopped = false,
            (End::Slave, Flow::SendStop) => self.send(Control::Stop),
            (End::Slave, Flow::SendStart) => self.send(Control::Start),
            (End::Master, Flow::SendStop) => self.press(Control::Stop),
            (End::Master, Flow::SendStart) => self.press(Control::Start),
        }
        self.note_flow(before);
    }

    /// 従属側から、加工せずに `which` の字を送る。
    fn send(&mut self, which: Control) {
        let character = self.termios.character(which);
        if character != 0 {
            self.discipline.output.push_back(character);
        }
    }

    /// 元側から `which` の字を打つ。
    fn press(&mut self, which: Control) {
        let character = self.termios.character(which);
        if character != 0 {
            self.typed(character);
        }
    }
}
