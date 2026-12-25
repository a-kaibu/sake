//! SingleStepTests の記録の形式 (MOO): 4 文字の名前と 32 ビットの長さ (小さい順) の付いた塊の並び。
//! `TEST` の塊は番号の後に、命令 (`BYTS`)・前の状態 (`INIT`)・後の状態 (`FINA`)・例外 (`EXCP`) の塊を持つ。

/// 記録のレジスタの並び (`RG32` の印のビットの順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Cr0,
    Cr3,
    Eax,
    Ebx,
    Ecx,
    Edx,
    Esi,
    Edi,
    Ebp,
    Esp,
    Cs,
    Ds,
    Es,
    Fs,
    Gs,
    Ss,
    Eip,
    Eflags,
    Dr6,
    Dr7,
}

impl Slot {
    /// 記録の並びのとおり。
    pub const ALL: [Slot; 20] = [
        Slot::Cr0,
        Slot::Cr3,
        Slot::Eax,
        Slot::Ebx,
        Slot::Ecx,
        Slot::Edx,
        Slot::Esi,
        Slot::Edi,
        Slot::Ebp,
        Slot::Esp,
        Slot::Cs,
        Slot::Ds,
        Slot::Es,
        Slot::Fs,
        Slot::Gs,
        Slot::Ss,
        Slot::Eip,
        Slot::Eflags,
        Slot::Dr6,
        Slot::Dr7,
    ];
}

/// 命令の前か後の状態。後の状態は、変わったものだけを持つ。
#[derive(Clone, Debug, Default)]
pub struct State {
    /// 記録にあるレジスタの値。
    pub regs: Vec<(Slot, u32)>,
    /// メモリ (線形番地と値)。
    pub ram: Vec<(u32, u8)>,
}

impl State {
    /// レジスタの値。
    #[must_use]
    pub fn reg(&self, slot: Slot) -> Option<u32> {
        self.regs.iter().find(|(name, _)| *name == slot).map(|&(_, value)| value)
    }
}

/// 記録の一つ。
#[derive(Clone, Debug, Default)]
pub struct Test {
    /// ファイルの中の番号。
    pub index: u32,
    /// 命令の文字の表現。
    pub name: String,
    /// 命令のバイト列。
    pub bytes: Vec<u8>,
    pub before: State,
    pub after: State,
    /// 起きた例外 (番号と、積んだ FLAGS の線形番地)。
    pub exception: Option<(u8, u32)>,
}

/// 読みかけの塊の並び。
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }

    fn word(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*head))
    }

    /// 次の塊の名前と中身。
    fn chunk(&mut self) -> Option<(&'a [u8], &'a [u8])> {
        let name = self.take(4)?;
        let len = usize::try_from(self.word()?).ok()?;
        Some((name, self.take(len)?))
    }
}

fn state(body: &[u8]) -> Option<State> {
    let mut chunks = Reader(body);
    let mut state = State::default();
    while !chunks.0.is_empty() {
        let (name, body) = chunks.chunk()?;
        let mut body = Reader(body);
        match name {
            b"RG32" => {
                let present = body.word()?;
                for (bit, slot) in Slot::ALL.into_iter().enumerate() {
                    if present >> bit & 1 != 0 {
                        state.regs.push((slot, body.word()?));
                    }
                }
            }
            b"RAM " => {
                for _ in 0..body.word()? {
                    let at = body.word()?;
                    let [value] = body.take(1)? else { return None };
                    state.ram.push((at, *value));
                }
            }
            _ => {}
        }
    }
    Some(state)
}

fn test(body: &[u8]) -> Option<Test> {
    let mut chunks = Reader(body);
    let mut test = Test { index: chunks.word()?, ..Test::default() };
    while !chunks.0.is_empty() {
        let (name, body) = chunks.chunk()?;
        let mut inner = Reader(body);
        match name {
            b"NAME" => {
                let len = usize::try_from(inner.word()?).ok()?;
                test.name = String::from_utf8_lossy(inner.take(len)?).into_owned();
            }
            b"BYTS" => {
                let len = usize::try_from(inner.word()?).ok()?;
                test.bytes = inner.take(len)?.to_vec();
            }
            b"INIT" => test.before = state(body)?,
            b"FINA" => test.after = state(body)?,
            b"EXCP" => {
                let [vector] = inner.take(1)? else { return None };
                test.exception = Some((*vector, inner.word()?));
            }
            _ => {}
        }
    }
    Some(test)
}

/// ファイル (伸長した後) の記録を全て読む。形式に合わなければ `None`。
#[must_use]
pub fn tests(file: &[u8]) -> Option<Vec<Test>> {
    let mut chunks = Reader(file);
    let mut tests = Vec::new();
    while !chunks.0.is_empty() {
        let (name, body) = chunks.chunk()?;
        if name == b"TEST" {
            tests.push(test(body)?);
        }
    }
    Some(tests)
}

/// 比べるのに要らない塊 (バスの周期 `CYCL` と `HASH`) を落とし、`every` 個ごとに一つの記録を残した写し。
#[must_use]
pub fn slim(file: &[u8], every: usize) -> Option<Vec<u8>> {
    let mut chunks = Reader(file);
    let mut out = Vec::new();
    let mut seen = 0usize;
    while !chunks.0.is_empty() {
        let (name, body) = chunks.chunk()?;
        if name != b"TEST" {
            continue;
        }
        let kept = seen.is_multiple_of(every);
        seen += 1;
        if !kept {
            continue;
        }
        let mut inner = Reader(body);
        let mut slimmed = inner.word()?.to_le_bytes().to_vec();
        while !inner.0.is_empty() {
            let (name, body) = inner.chunk()?;
            if name != b"CYCL" && name != b"HASH" {
                put(&mut slimmed, name, body)?;
            }
        }
        put(&mut out, name, &slimmed)?;
    }
    Some(out)
}

fn put(out: &mut Vec<u8>, name: &[u8], body: &[u8]) -> Option<()> {
    out.extend_from_slice(name);
    out.extend_from_slice(&u32::try_from(body.len()).ok()?.to_le_bytes());
    out.extend_from_slice(body);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, name, body);
        out
    }

    /// 番号 `index` の記録: EAX だけの前の状態と、一バイトのメモリの後の状態と、捨ててよい周期。
    fn record(index: u32) -> Vec<u8> {
        let before = chunk(b"RG32", &[4u32.to_le_bytes(), 0x1234_5678u32.to_le_bytes()].concat());
        let after = chunk(b"RAM ", &[&1u32.to_le_bytes()[..], &0x10u32.to_le_bytes(), &[0xAB]].concat());
        let body = [
            index.to_le_bytes().to_vec(),
            chunk(b"NAME", &[&3u32.to_le_bytes()[..], b"nop"].concat()),
            chunk(b"BYTS", &[&1u32.to_le_bytes()[..], &[0x90]].concat()),
            chunk(b"INIT", &before),
            chunk(b"FINA", &after),
            chunk(b"CYCL", &[0; 40]),
        ];
        chunk(b"TEST", &body.concat())
    }

    #[test]
    fn slimming_keeps_what_the_comparison_reads() {
        let file = [chunk(b"MOO ", &[1, 1]), record(0), record(1), record(2)].concat();
        let slimmed = slim(&file, 2).unwrap();
        assert!(!slimmed.windows(4).any(|name| name == b"CYCL"));
        let kept = tests(&slimmed).unwrap();
        assert_eq!(kept.iter().map(|test| test.index).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(kept[1].name, "nop");
        assert_eq!(kept[1].bytes, [0x90]);
        assert_eq!(kept[1].before.reg(Slot::Eax), Some(0x1234_5678));
        assert_eq!(kept[1].before.reg(Slot::Ebx), None);
        assert_eq!(kept[1].after.ram, [(0x10, 0xAB)]);
        assert!(tests(&file[..file.len() - 1]).is_none(), "途中で切れたファイル");
    }
}
