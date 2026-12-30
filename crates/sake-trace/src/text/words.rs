//! 一行の語の読み方。

use super::*;

/// 一行の語を順に読む。
pub(super) struct Words<'a> {
    pub(super) words: core::str::Split<'a, char>,
    pub(super) line: usize,
}

impl<'a> Words<'a> {
    /// この行の番号と `reason` の形の誤り。
    pub(super) const fn bad(&self, reason: &'static str) -> ReplayError {
        ReplayError::Format { line: self.line, reason }
    }

    /// 次の語を返し、一つ読み進める。
    pub(super) fn word(&mut self) -> Result<&'a str, ReplayError> {
        self.words.next().ok_or_else(|| self.bad("語が足りない"))
    }

    /// 語が残っていない。
    pub(super) fn end(mut self) -> Result<(), ReplayError> {
        if self.words.next().is_some() { Err(self.bad("余分な語")) } else { Ok(()) }
    }

    /// 次の語を数として読んで返す。
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, ReplayError>)]
    pub(super) fn u64(&mut self) -> Result<u64, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("数でない"))
    }

    /// 次の語を数として読んで返す。
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, ReplayError>)]
    pub(super) fn u32(&mut self) -> Result<u32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの数でない"))
    }

    /// 次の語を数として読んで返す。
    #[flux_rs::spec(fn(&mut Self) -> Result<i32, ReplayError>)]
    pub(super) fn i32(&mut self) -> Result<i32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの符号つきの数でない"))
    }

    /// 次の語をナノ秒の時刻として読んで返す。
    pub(super) fn instant(&mut self) -> Result<Instant, ReplayError> {
        self.u64().map(Instant::from_nanos)
    }

    /// `none` なら `None`、数ならナノ秒の時刻。
    pub(super) fn maybe_instant(&mut self) -> Result<Option<Instant>, ReplayError> {
        match self.word()? {
            "none" => Ok(None),
            word => word.parse().map(|nanos| Some(Instant::from_nanos(nanos))).map_err(|_| self.bad("none でも時刻でもない")),
        }
    }

    /// `none` なら要求が無い、`pending` なら時刻の分からない要求がある、数ならその時刻に終端する。
    pub(super) fn ready(&mut self) -> Result<Ready, ReplayError> {
        match self.word()? {
            "none" => Ok(Ready::Idle),
            "pending" => Ok(Ready::Pending),
            word => word.parse().map(|nanos| Ready::At(Instant::from_nanos(nanos))).map_err(|_| self.bad("none でも pending でも時刻でもない")),
        }
    }

    /// `down` なら押した、`up` なら離した。
    fn press(&mut self) -> Result<bool, ReplayError> {
        match self.word()? {
            "down" => Ok(true),
            "up" => Ok(false),
            _ => Err(self.bad("down か up")),
        }
    }

    /// 16 進のバイト列を UTF-8 の文字列として返す。
    fn text(&mut self) -> Result<String, ReplayError> {
        let bytes = self.hex()?;
        String::from_utf8(bytes).map_err(|_| self.bad("UTF-8 でない"))
    }

    /// `none` なら `None`、そうでなければ `input` の書いた語の列を読んだ入力。
    pub(super) fn input(&mut self) -> Result<Option<InputEvent>, ReplayError> {
        let event = match self.word()? {
            "none" => return Ok(None),
            "move" => {
                let x = self.word()?.parse().map_err(|_| self.bad("座標でない"))?;
                let y = self.word()?.parse().map_err(|_| self.bad("座標でない"))?;
                InputEvent::Move { x, y }
            }
            "button" => {
                let button = match self.word()? {
                    "left" => Button::Left,
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => return Err(self.bad("知らないボタン")),
                };
                InputEvent::Button { button, down: self.press()? }
            }
            "wheel" => InputEvent::Wheel { delta: self.word()?.parse().map_err(|_| self.bad("ホイールの量でない"))? },
            "key" => {
                let vk = Vk(self.word()?.parse().map_err(|_| self.bad("仮想キーでない"))?);
                let code = self.word()?.parse().map_err(|_| self.bad("走査コードでない"))?;
                let extended = match self.word()? {
                    "e" => true,
                    "-" => false,
                    _ => return Err(self.bad("e か -")),
                };
                InputEvent::Key { vk, scan: Scan { code, extended }, down: self.press()? }
            }
            "text" => {
                let unit = self.word()?.parse().map_err(|_| self.bad("UTF-16 の単位でない"))?;
                InputEvent::Text { unit, down: self.press()? }
            }
            "focus" => match self.word()? {
                "in" => InputEvent::Focus { focused: true },
                "out" => InputEvent::Focus { focused: false },
                _ => return Err(self.bad("in か out")),
            },
            "ime" => InputEvent::Ime(match self.word()? {
                "start" => Ime::Start,
                "compose" => Ime::Compose { text: self.text()? },
                "commit" => Ime::Commit { text: self.text()? },
                "end" => Ime::End,
                _ => return Err(self.bad("知らない IME の出来事")),
            }),
            "restore" => InputEvent::Restore,
            _ => return Err(self.bad("知らない入力")),
        };
        Ok(Some(event))
    }

    /// `-` なら空、そうでなければ 2 桁ずつ読んだバイト列。
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u8>, ReplayError>)]
    pub(super) fn hex(&mut self) -> Result<Vec<u8>, ReplayError> {
        let word = self.word()?;
        unhex(word).ok_or_else(|| self.bad("16 進のバイト列でない"))
    }

    /// `io` の書いた語を読んだ要求の識別。
    pub(super) fn io(&mut self) -> Result<IoKey, ReplayError> {
        let word = self.word()?;
        let mut parts = word.split('.');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(slot), Some(generation), Some(issuer), None) => match (slot.parse(), generation.parse(), issuer.parse()) {
                (Ok(slot), Ok(generation), Ok(issuer)) => Ok(IoKey { slot, generation, issuer }),
                _ => Err(self.bad("I/O 要求の番号でない")),
            },
            _ => Err(self.bad("I/O 要求の形でない")),
        }
    }

    /// 要求の識別と部分の番号の組。
    pub(super) fn ticket(&mut self) -> Result<TicketKey, ReplayError> {
        Ok(TicketKey { io: self.io()?, part: self.u32()? })
    }

    /// その名前の失敗。
    pub(super) fn error(&mut self) -> Result<StorageError, ReplayError> {
        let word = self.word()?;
        StorageError::ALL.into_iter().find(|candidate| error(*candidate) == word).ok_or_else(|| self.bad("知らない失敗"))
    }

    /// `.` なら部分の無い道筋、そうでなければ `/` で区切った部分ごとの道筋。
    pub(super) fn path(&mut self) -> Result<HostPath, ReplayError> {
        let word = self.word()?;
        if word == "." {
            return Ok(HostPath::new(Vec::new()));
        }
        let parts = word.split('/').map(|part| unhex(part).and_then(Wtf8::from_bytes)).collect::<Option<Vec<_>>>();
        parts.map(HostPath::new).ok_or_else(|| self.bad("道筋の形でない"))
    }

    /// `how` の書いた二つの語を読んだ開き方。
    pub(super) fn how(&mut self) -> Result<OpenHow, ReplayError> {
        let flags = self.word()?.as_bytes();
        let create = match self.word()? {
            "never" => Create::Never,
            "if-missing" => Create::IfMissing,
            "new" => Create::New,
            _ => return Err(self.bad("知らない作り方")),
        };
        let flag = |at: usize, name: u8| match flags.get(at) {
            Some(&byte) if byte == name => Some(true),
            Some(b'-') => Some(false),
            Some(_) | None => None,
        };
        match (flag(0, b'r'), flag(1, b'w'), flag(2, b't'), flags.len()) {
            (Some(read), Some(write), Some(truncate), 3) => Ok(OpenHow { read, write, create, truncate }),
            _ => Err(self.bad("開き方の形でない")),
        }
    }

    /// `outcome` の書いた語を読んだ結果。
    pub(super) fn outcome(&mut self) -> Result<IoOutcome, ReplayError> {
        match self.word()? {
            "done" => Ok(IoOutcome::Done { transferred: self.u64()? }),
            "failed" => Ok(IoOutcome::Failed { error: HostError::new(self.u32()?), transferred: self.u64()? }),
            "cancelled" => Ok(IoOutcome::Cancelled { transferred: self.u64()? }),
            _ => Err(self.bad("知らない結果")),
        }
    }
}
