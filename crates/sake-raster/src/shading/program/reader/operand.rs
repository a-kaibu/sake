//! 命令の語の列から引数を読む。

use super::*;

/// 引数の頭の語の、種類と要素の選び方と番号。
#[derive(Debug)]
pub(super) struct Operand {
    /// 頭の語。
    pub(super) token: u32,
    /// 符号と絶対値の印。
    pub(super) change: usize,
    /// 番号。
    pub(super) indexes: Vec<usize>,
    /// 最後の番号に足すレジスタ。
    pub(super) moved: Option<Moved>,
    /// 即値。
    pub(super) literal: [u32; PARTS],
}

/// 0 の即値 (構造の番号の無い読み書き)。
pub(super) const ZERO: Read = Read { value: Value::Literal([0; PARTS]), absolute: false, negative: false };

/// 即値の種類。
pub(super) const LITERAL: usize = 4;

impl Operand {
    /// 次の引数。
    ///
    /// # 契約
    /// - 拒む: 語が足りないか、受けない番号の表し方か、最後でない番号にレジスタを足すなら `None`
    /// - 後: 引数の頭と番号と即値 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn read(words: &mut Tokens<'_>) -> Option<Self> {
        let token = words.next()?;
        let change = match token >> 31 {
            0 => 0,
            _ => bits(words.next().filter(|extra| extra & 0x3F == 1)?, 6, 8),
        };
        let mut literal = [0; PARTS];
        let mut indexes = Vec::new();
        let mut moved = None;
        if bits(token, 12, 8) == LITERAL {
            match token & 3 {
                1 => literal = [words.next()?; PARTS],
                2 => {
                    for part in &mut literal {
                        *part = words.next()?;
                    }
                }
                _ => return None,
            }
        } else {
            for shift in [22, 25, 28].into_iter().take(bits(token, 20, 2)) {
                if moved.is_some() {
                    return None;
                }
                let (index, added) = Self::index(words, bits(token, shift, 3))?;
                indexes.push(index);
                moved = added;
            }
        }
        Some(Operand { token, change, indexes, moved, literal })
    }

    /// 表し方 `form` の番号と、それに足すレジスタ。
    ///
    /// # 契約
    /// - 拒む: 即値・レジスタ・その和の他の表し方なら `None`
    /// - 後: 番号 (無ければ 0) とレジスタ @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn index(words: &mut Tokens<'_>, form: usize) -> Option<(usize, Option<Moved>)> {
        let number = match form {
            0 | 3 => words.number()?,
            2 => 0,
            _ => return None,
        };
        Some((number, if form == 0 { None } else { Some(Self::added(words)?) }))
    }

    /// 番号に足すレジスタ。
    ///
    /// # 契約
    /// - 拒む: 一時のレジスタの一つの要素でなければ `None`
    /// - 後: レジスタと要素 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn added(words: &mut Tokens<'_>) -> Option<Moved> {
        let inner = Operand::read(words)?;
        let Place::Temp(temp) = inner.place()? else { return None };
        (inner.token & 0xF == 0xA && inner.change == 0).then(|| Moved { temp, part: bits(inner.token, 4, 2) })
    }

    /// 番号の指す置き場所。
    ///
    /// # 契約
    /// - 拒む: 値を持つレジスタでなければ `None`
    /// - 後: 種類と番号の置き場所 @test(the_used_shaders_are_read)
    pub(super) fn place(&self) -> Option<Place> {
        Some(match (bits(self.token, 12, 8), self.moved, self.indexes.as_slice()) {
            (0, None, [at]) => Place::Temp(*at),
            (1, None, [at]) => Place::Input(*at),
            (2, None, [at]) => Place::Output(*at),
            (3, _, [array, at]) => Place::Array(*array, *at),
            (8, _, [slot, at]) => Place::Constant(*slot, *at),
            (9, _, [at]) => Place::Table(*at),
            (12, None, []) => Place::Depth,
            // 計算の段の糸の番号は、番号を持たない引数。宣言の順に入力のレジスタに置く。
            (kind, None, []) => Place::Input(thread(kind)?.1),
            _ => return None,
        })
    }

    /// 資源か取り方の口の番号。
    ///
    /// # 契約
    /// - 拒む: レジスタを足さない一つの番号でなければ `None`
    /// - 後: その番号 @test(the_used_shaders_are_read)
    pub(super) const fn slot(&self) -> Option<usize> {
        match (self.moved, self.indexes.as_slice()) {
            (None, [slot]) => Some(*slot),
            _ => None,
        }
    }

    /// 並べ替えの四つの要素。
    ///
    /// # 契約
    /// - 拒む: 書く要素の覆いなら `None`
    /// - 後: 並べ替えか、一つの要素の四つの写し @test(the_used_shaders_are_read)
    pub(super) fn parts(&self) -> Option<[usize; PARTS]> {
        match self.token & 0xF {
            0x6 => Some([4, 6, 8, 10].map(|at| bits(self.token, at, 2))),
            0xA => Some([bits(self.token, 4, 2); PARTS]),
            0x1 | 0x5 | 0x9 => Some([0; PARTS]),
            _ => None,
        }
    }
}

/// 引数の種類 `kind` の糸の番号と、それを置く入力のレジスタ。
///
/// # 契約
/// - 拒む: 糸の番号でない種類は `None`
/// - 後: 種類ごとの番号 @test(a_compute_shader_is_read)
pub(super) const fn thread(kind: usize) -> Option<(System, usize)> {
    match kind {
        32 => Some((System::ThreadId, 0)),
        33 => Some((System::GroupId, 1)),
        34 => Some((System::ThreadInGroup, 2)),
        36 => Some((System::FlatInGroup, 3)),
        _ => None,
    }
}
