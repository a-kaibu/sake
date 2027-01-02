//! 呼び出しの番号。

use sake_num::{Absent, OrAbsent as _};

use super::{CLASS, Function};

impl Function {
    /// RAX に置く値。
    ///
    /// # 契約
    /// - 後: [`CLASS`] と番号 @test(numbers_and_functions_match)
    #[must_use]
    pub fn number(self) -> u32 {
        let at = (0..).zip(Function::ALL).find(|(_, function)| *function == self).map(|(at, _)| at).absent(Absent::NotFound, u32::MAX);
        CLASS | at
    }

    /// `number` の呼び出し。
    ///
    /// # 契約
    /// - 後: [`Function::number`] の逆。他の値は None @test(numbers_and_functions_match)
    #[must_use]
    pub fn from_number(number: u32) -> Option<Function> {
        // 番号は並びの位置なので、探さずに引く (libSystem の呼び出しのたびに通る)。
        let at = usize::try_from(number.checked_sub(CLASS)?).ok()?;
        Function::ALL.get(at).copied()
    }
}
