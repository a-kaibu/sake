//! 条件コード。

use crate::state::Flags;

/// 条件。命令の中の 4 ビットの番号の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// OF = 1
    O,
    /// OF = 0
    No,
    /// CF = 1
    B,
    /// CF = 0
    Ae,
    /// ZF = 1
    E,
    /// ZF = 0
    Ne,
    /// CF = 1 または ZF = 1
    Be,
    /// CF = 0 かつ ZF = 0
    A,
    /// SF = 1
    S,
    /// SF = 0
    Ns,
    /// PF = 1
    P,
    /// PF = 0
    Np,
    /// SF ≠ OF
    L,
    /// SF = OF
    Ge,
    /// ZF = 1 または SF ≠ OF
    Le,
    /// ZF = 0 かつ SF = OF
    G,
}

impl Cond {
    /// 命令の中の番号の下位 4 ビットから決める。
    ///
    /// # 契約
    /// - 後: 番号の下位 4 ビットの条件 @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn from_bits(bits: u8) -> Cond {
        match bits & 15 {
            0 => Cond::O,
            1 => Cond::No,
            2 => Cond::B,
            3 => Cond::Ae,
            4 => Cond::E,
            5 => Cond::Ne,
            6 => Cond::Be,
            7 => Cond::A,
            8 => Cond::S,
            9 => Cond::Ns,
            10 => Cond::P,
            11 => Cond::Np,
            12 => Cond::L,
            13 => Cond::Ge,
            14 => Cond::Le,
            _ => Cond::G,
        }
    }

    /// `flags` のもとで成り立つか。
    ///
    /// # 契約
    /// - 後: `flags` のもとで条件が成り立てば `true` @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn holds(self, flags: Flags) -> bool {
        let (cf, zf, sf, of, pf) = (
            flags.any(Flags::CF),
            flags.any(Flags::ZF),
            flags.any(Flags::SF),
            flags.any(Flags::OF),
            flags.any(Flags::PF),
        );
        match self {
            Cond::O => of,
            Cond::No => !of,
            Cond::B => cf,
            Cond::Ae => !cf,
            Cond::E => zf,
            Cond::Ne => !zf,
            Cond::Be => cf || zf,
            Cond::A => !cf && !zf,
            Cond::S => sf,
            Cond::Ns => !sf,
            Cond::P => pf,
            Cond::Np => !pf,
            Cond::L => sf != of,
            Cond::Ge => sf == of,
            Cond::Le => zf || sf != of,
            Cond::G => !zf && sf == of,
        }
    }
}
