//! 端末の設定 (`struct termios`)。

use sake_num::{Absent, OrAbsent as _};

/// `TCGETS` の構造体のバイト数。
/// `CLOCAL`。
const CARRIER: u32 = 0o4000;

/// `struct termios` の大きさ。
pub const TERMIOS_SIZE: usize = 36;

pub(super) const ISTRIP: u32 = 0o40;
pub(super) const INLCR: u32 = 0o100;
pub(super) const IGNCR: u32 = 0o200;
pub(super) const ICRNL: u32 = 0o400;
pub(super) const IUCLC: u32 = 0o1000;
pub(super) const IXON: u32 = 0o2000;
pub(super) const IXANY: u32 = 0o4000;
pub(super) const IUTF8: u32 = 0o40000;
pub(super) const PARMRK: u32 = 0o10;

pub(super) const OPOST: u32 = 0o1;
pub(super) const OLCUC: u32 = 0o2;
pub(super) const ONLCR: u32 = 0o4;
pub(super) const OCRNL: u32 = 0o10;
pub(super) const ONOCR: u32 = 0o20;
pub(super) const ONLRET: u32 = 0o40;
/// 出力のタブを空白に替える (`TAB3`)。
pub(super) const XTABS: u32 = 0o14000;

/// 端末の扱いの旗 (`c_lflag`)。
pub struct Local;

impl Local {
    /// `ISIG`。
    pub const SIGNALS: u32 = 0o1;
    /// `ICANON`。
    pub const CANONICAL: u32 = 0o2;
    /// `ECHO`。
    pub const ECHO: u32 = 0o10;
    /// `ECHOE`。
    pub const ECHO_ERASE: u32 = 0o20;
    /// `ECHOK`。
    pub const ECHO_KILL: u32 = 0o40;
    /// `ECHONL`。
    pub const ECHO_NEWLINE: u32 = 0o100;
    /// `NOFLSH`。
    pub const NO_FLUSH: u32 = 0o200;
    /// `ECHOCTL`。
    pub const ECHO_CONTROL: u32 = 0o1000;
    /// `ECHOPRT`。
    pub const ECHO_PRINT: u32 = 0o2000;
    /// `ECHOKE`。
    pub const ECHO_KILL_ERASE: u32 = 0o4000;
    /// `TOSTOP`: 後ろのグループの書きを止める。
    pub const STOP_BACKGROUND_WRITES: u32 = 0o400;
    /// `IEXTEN`。
    pub const EXTENDED: u32 = 0o100_000;
}

/// 特別な字の番号 (`c_cc` の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// `VINTR`。
    Interrupt,
    /// `VQUIT`。
    Quit,
    /// `VERASE`。
    Erase,
    /// `VKILL`。
    Kill,
    /// `VEOF`。
    End,
    /// `VTIME`。
    Time,
    /// `VMIN`。
    Minimum,
    /// `VSTART`。
    Start,
    /// `VSTOP`。
    Stop,
    /// `VSUSP`。
    Suspend,
    /// `VEOL`。
    Line,
    /// `VREPRINT`。
    Reprint,
    /// `VWERASE`。
    WordErase,
    /// `VLNEXT`。
    Literal,
    /// `VEOL2`。
    SecondLine,
}

impl Control {
    const fn index(self) -> usize {
        match self {
            Control::Interrupt => 0,
            Control::Quit => 1,
            Control::Erase => 2,
            Control::Kill => 3,
            Control::End => 4,
            Control::Time => 5,
            Control::Minimum => 6,
            Control::Start => 8,
            Control::Stop => 9,
            Control::Suspend => 10,
            Control::Line => 11,
            Control::Reprint => 12,
            Control::WordErase => 14,
            Control::Literal => 15,
            Control::SecondLine => 16,
        }
    }
}

/// 端末の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Termios {
    input: u32,
    output: u32,
    control: u32,
    local: u32,
    line: u8,
    characters: [u8; 19],
}

impl Default for Termios {
    /// 開いたばかりの疑似端末の従属側の設定。
    fn default() -> Termios {
        let mut characters = [0; 19];
        for (control, byte) in [(Control::Interrupt, 3), (Control::Quit, 28), (Control::Erase, 127), (Control::Kill, 21), (Control::End, 4), (Control::Minimum, 1), (Control::Start, 17), (Control::Stop, 19), (Control::Suspend, 26), (Control::Reprint, 18), (Control::WordErase, 23), (Control::Literal, 22)] {
            if let Some(slot) = characters.get_mut(control.index()) {
                *slot = byte;
            }
        }
        // (`VDISCARD`)
        if let Some(slot) = characters.get_mut(13) {
            *slot = 15;
        }
        Termios { input: ICRNL | IXON, output: OPOST | ONLCR, control: 0o277, local: 0o105_073, line: 0, characters }
    }
}

impl Termios {
    /// 受信の線の状態を見ないか (`CLOCAL`)。
    #[must_use]
    pub const fn carrier_ignored(&self) -> bool {
        self.control & CARRIER != 0
    }

    /// `CLOCAL` を `ignored` にした設定。
    ///
    /// # 契約
    /// - 後: `carrier_ignored` は `ignored` @test(sake-tty-core tests::the_carrier_flag_changes_nothing_else)
    #[must_use]
    pub const fn ignoring_carrier(&self, ignored: bool) -> Termios {
        let mut changed = *self;
        changed.control = if ignored { changed.control | CARRIER } else { changed.control & !CARRIER };
        changed
    }

    /// `TCSETS` の 36 バイトから。
    ///
    /// # 契約
    /// - 後: [`Termios::bytes`] の逆 @test(sake-tty-core tests::the_structure_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8; TERMIOS_SIZE]) -> Termios {
        let word = |at: usize| {
            let mut value = [0; 4];
            for (to, from) in value.iter_mut().zip(bytes.iter().skip(at)) {
                *to = *from;
            }
            u32::from_le_bytes(value)
        };
        let mut characters = [0; 19];
        for (to, from) in characters.iter_mut().zip(bytes.iter().skip(17)) {
            *to = *from;
        }
        Termios { input: word(0), output: word(4), control: word(8), local: word(12), line: bytes[16], characters }
    }

    /// `TCGETS` の 36 バイト。
    #[must_use]
    pub fn bytes(&self) -> [u8; TERMIOS_SIZE] {
        let mut bytes = [0; TERMIOS_SIZE];
        let words = [self.input, self.output, self.control, self.local].into_iter().flat_map(u32::to_le_bytes);
        for (to, from) in bytes.iter_mut().zip(words.chain([self.line]).chain(self.characters)) {
            *to = from;
        }
        bytes
    }

    /// 扱いの旗 `flag` があるか。
    #[must_use]
    pub const fn local(&self, flag: u32) -> bool {
        self.local & flag != 0
    }

    pub(super) const fn input_has(&self, flag: u32) -> bool {
        self.input & flag != 0
    }

    pub(super) const fn output_has(&self, flag: u32) -> bool {
        self.output & flag != 0
    }

    pub(super) const fn expands_tabs(&self) -> bool {
        self.output & XTABS == XTABS
    }

    /// 特別な字 `which`。0 の字は働かない (`_POSIX_VDISABLE` は 0)。
    #[must_use]
    pub fn character(&self, which: Control) -> u8 {
        self.characters.get(which.index()).copied().absent(Absent::PastEnd, 0)
    }
}
