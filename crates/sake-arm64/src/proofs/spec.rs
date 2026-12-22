//! Isla が公式の Arm の Sail のモデルから導いた、命令の語ごとの終わりの状態。
//!
//! `checks/arm64-oracle/isla.sh` が書き出す。手で直さない。

use super::{agree, data, set, signed, x};
use crate::state::Cpu;

/// ADD_32_addsub_ext
fn w0b220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4006 = (v3957 as u32).wrapping_add(((v3959 as u32) & 0xff_u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4006);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_ext
fn w0b223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4007 = (v3957 as u32).wrapping_add((((v3959 as u32) & 0xffff_u32) << 4)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4007);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_imm
fn w11000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3988 = (v3949 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3988);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_imm
fn w11333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3990 = (v3949 as u32).wrapping_add(0xccc_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3990);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_imm
fn w117ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3990 = (v3949 as u32).wrapping_add(0xfff000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3990);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_shift
fn w0b020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v3998 = (v3953 as u32).wrapping_add((v3955 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3998);
        return Some(end);
    }
    None
}

/// ADD_32_addsub_shift
fn w0b023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v3999 = (v3953 as u32).wrapping_add(((v3955 as u32) << 12)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3999);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_ext
fn w8b220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4006 = v3957.wrapping_add((v3959 & 0xff_u64));
        let mut end = *cpu;
        set(&mut end, 0, v4006);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_ext
fn w8b223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4007 = v3957.wrapping_add(((v3959 & 0xffff_u64) << 4));
        let mut end = *cpu;
        set(&mut end, 0, v4007);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_imm
fn w91000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3988 = v3949;
        let mut end = *cpu;
        set(&mut end, 0, v3988);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_imm
fn w91333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3990 = v3949.wrapping_add(0xccc_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3990);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_imm
fn w917ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3990 = v3949.wrapping_add(0xfff000_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3990);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_shift
fn w8b020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v3998 = v3953.wrapping_add(v3955);
        let mut end = *cpu;
        set(&mut end, 0, v3998);
        return Some(end);
    }
    None
}

/// ADD_64_addsub_shift
fn w8b023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v3999 = v3953.wrapping_add((v3955 << 12));
        let mut end = *cpu;
        set(&mut end, 0, v3999);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_ext
fn w4b220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4009 = (v3957 as u32).wrapping_add((!((v3959 as u32) & 0xff_u32))).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4009);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_ext
fn w4b223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4010 = (v3957 as u32).wrapping_add((!(((v3959 as u32) & 0xffff_u32) << 4))).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4010);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_imm
fn w51000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = (v3949 as u32).wrapping_add((0xffffffff_u128 as u32)).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_imm
fn w51333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = (v3949 as u32).wrapping_add((0xfffff333_u128 as u32)).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_imm
fn w517ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = (v3949 as u32).wrapping_add((0xff000fff_u128 as u32)).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_shift
fn w4b020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v4001 = (v3953 as u32).wrapping_add((!(v3955 as u32))).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4001);
        return Some(end);
    }
    None
}

/// SUB_32_addsub_shift
fn w4b023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v4002 = (v3953 as u32).wrapping_add((!((v3955 as u32) << 12))).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4002);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_ext
fn wcb220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4009 = v3957.wrapping_add((!(v3959 & 0xff_u64))).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v4009);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_ext
fn wcb223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3959 = x(cpu, 2);
        let v4010 = v3957.wrapping_add((!((v3959 & 0xffff_u64) << 4))).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v4010);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_imm
fn wd1000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = v3949.wrapping_add((0xffffffffffffffff_u128 as u64)).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_imm
fn wd1333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = v3949.wrapping_add((0xfffffffffffff333_u128 as u64)).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_imm
fn wd17ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3992 = v3949.wrapping_add((0xffffffffff000fff_u128 as u64)).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_shift
fn wcb020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v4001 = v3953.wrapping_add((!v3955)).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v4001);
        return Some(end);
    }
    None
}

/// SUB_64_addsub_shift
fn wcb023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3955 = x(cpu, 2);
        let v4002 = v3953.wrapping_add((!(v3955 << 12))).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v4002);
        return Some(end);
    }
    None
}

/// ADDS_32S_addsub_ext
fn w2b220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957 as u32;
        let v3959 = x(cpu, 2);
        let v3964 = (v3959 as u32) & 0xff_u32;
        let v3969 = (v3958 as u128).wrapping_add((v3964 as u128));
        let v3977 = (v3969 as u32) == 0x0_u32;
        let v3982 = ((v3969 as u32) as u128) == v3969;
        let v4005 = (((((((((v3969 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3977) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3982) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3969 as u32) as u128), 32) as u128) == (signed((v3958 as u128), 32) as u128).wrapping_add((signed((v3964 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4006 = (v4005 >> 3) & 0x1_u8;
        let v4007 = (v4005 >> 2) & 0x1_u8;
        let v4008 = (v4005 >> 1) & 0x1_u8;
        let v4009 = v4005 & 0x1_u8;
        let v4010 = (v3969 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4006 == 1;
        end.nzcv.z = v4007 == 1;
        end.nzcv.c = v4008 == 1;
        end.nzcv.v = v4009 == 1;
        set(&mut end, 0, v4010);
        return Some(end);
    }
    None
}

/// ADDS_32S_addsub_ext
fn w2b223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957 as u32;
        let v3959 = x(cpu, 2);
        let v3965 = ((v3959 as u32) & 0xffff_u32) << 4;
        let v3970 = (v3958 as u128).wrapping_add((v3965 as u128));
        let v3978 = (v3970 as u32) == 0x0_u32;
        let v3983 = ((v3970 as u32) as u128) == v3970;
        let v4006 = (((((((((v3970 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3978) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3983) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u32) as u128), 32) as u128) == (signed((v3958 as u128), 32) as u128).wrapping_add((signed((v3965 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4007 = (v4006 >> 3) & 0x1_u8;
        let v4008 = (v4006 >> 2) & 0x1_u8;
        let v4009 = (v4006 >> 1) & 0x1_u8;
        let v4010 = v4006 & 0x1_u8;
        let v4011 = (v3970 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4007 == 1;
        end.nzcv.z = v4008 == 1;
        end.nzcv.c = v4009 == 1;
        end.nzcv.v = v4010 == 1;
        set(&mut end, 0, v4011);
        return Some(end);
    }
    None
}

/// ADDS_32S_addsub_imm
fn w31000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3953 = v3950 as u128;
        let v3959 = (v3953 as u32) == 0x0_u32;
        let v3964 = ((v3953 as u32) as u128) == v3953;
        let v3987 = (((((((((v3953 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3959) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3964) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3953 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3988 = (v3987 >> 3) & 0x1_u8;
        let v3989 = (v3987 >> 2) & 0x1_u8;
        let v3990 = (v3987 >> 1) & 0x1_u8;
        let v3991 = v3987 & 0x1_u8;
        let v3992 = (v3953 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3988 == 1;
        end.nzcv.z = v3989 == 1;
        end.nzcv.c = v3990 == 1;
        end.nzcv.v = v3991 == 1;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// ADDS_32S_addsub_imm
fn w31333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3954 = (v3950 as u128).wrapping_add(0xccc_u128);
        let v3961 = (v3954 as u32) == 0x0_u32;
        let v3966 = ((v3954 as u32) as u128) == v3954;
        let v3989 = (((((((((v3954 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3961) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3966) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3954 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128).wrapping_add(0xccc_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3990 = (v3989 >> 3) & 0x1_u8;
        let v3991 = (v3989 >> 2) & 0x1_u8;
        let v3992 = (v3989 >> 1) & 0x1_u8;
        let v3993 = v3989 & 0x1_u8;
        let v3994 = (v3954 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3990 == 1;
        end.nzcv.z = v3991 == 1;
        end.nzcv.c = v3992 == 1;
        end.nzcv.v = v3993 == 1;
        set(&mut end, 0, v3994);
        return Some(end);
    }
    None
}

/// ADDS_32S_addsub_imm
fn w317ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3954 = (v3950 as u128).wrapping_add(0xfff000_u128);
        let v3961 = (v3954 as u32) == 0x0_u32;
        let v3966 = ((v3954 as u32) as u128) == v3954;
        let v3989 = (((((((((v3954 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3961) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3966) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3954 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128).wrapping_add(0xfff000_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3990 = (v3989 >> 3) & 0x1_u8;
        let v3991 = (v3989 >> 2) & 0x1_u8;
        let v3992 = (v3989 >> 1) & 0x1_u8;
        let v3993 = v3989 & 0x1_u8;
        let v3994 = (v3954 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3990 == 1;
        end.nzcv.z = v3991 == 1;
        end.nzcv.c = v3992 == 1;
        end.nzcv.v = v3993 == 1;
        set(&mut end, 0, v3994);
        return Some(end);
    }
    None
}

/// ADDS_32_addsub_shift
fn w2b020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953 as u32;
        let v3955 = x(cpu, 2);
        let v3956 = v3955 as u32;
        let v3961 = (v3954 as u128).wrapping_add((v3956 as u128));
        let v3969 = (v3961 as u32) == 0x0_u32;
        let v3974 = ((v3961 as u32) as u128) == v3961;
        let v3997 = (((((((((v3961 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3969) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3974) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3961 as u32) as u128), 32) as u128) == (signed((v3954 as u128), 32) as u128).wrapping_add((signed((v3956 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v3998 = (v3997 >> 3) & 0x1_u8;
        let v3999 = (v3997 >> 2) & 0x1_u8;
        let v4000 = (v3997 >> 1) & 0x1_u8;
        let v4001 = v3997 & 0x1_u8;
        let v4002 = (v3961 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3998 == 1;
        end.nzcv.z = v3999 == 1;
        end.nzcv.c = v4000 == 1;
        end.nzcv.v = v4001 == 1;
        set(&mut end, 0, v4002);
        return Some(end);
    }
    None
}

/// ADDS_32_addsub_shift
fn w2b023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953 as u32;
        let v3955 = x(cpu, 2);
        let v3957 = (v3955 as u32) << 12;
        let v3962 = (v3954 as u128).wrapping_add((v3957 as u128));
        let v3970 = (v3962 as u32) == 0x0_u32;
        let v3975 = ((v3962 as u32) as u128) == v3962;
        let v3998 = (((((((((v3962 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3970) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3975) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3962 as u32) as u128), 32) as u128) == (signed((v3954 as u128), 32) as u128).wrapping_add((signed((v3957 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v3999 = (v3998 >> 3) & 0x1_u8;
        let v4000 = (v3998 >> 2) & 0x1_u8;
        let v4001 = (v3998 >> 1) & 0x1_u8;
        let v4002 = v3998 & 0x1_u8;
        let v4003 = (v3962 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3999 == 1;
        end.nzcv.z = v4000 == 1;
        end.nzcv.c = v4001 == 1;
        end.nzcv.v = v4002 == 1;
        set(&mut end, 0, v4003);
        return Some(end);
    }
    None
}

/// ADDS_64S_addsub_ext
fn wab220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957;
        let v3959 = x(cpu, 2);
        let v3964 = v3959 & 0xff_u64;
        let v3969 = (v3958 as u128).wrapping_add((v3964 as u128));
        let v3977 = (v3969 as u64) == 0x0_u64;
        let v3982 = ((v3969 as u64) as u128) == v3969;
        let v4005 = (((((((((v3969 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3977) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3982) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3969 as u64) as u128), 64) as u128) == (signed((v3958 as u128), 64) as u128).wrapping_add((signed((v3964 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4006 = (v4005 >> 3) & 0x1_u8;
        let v4007 = (v4005 >> 2) & 0x1_u8;
        let v4008 = (v4005 >> 1) & 0x1_u8;
        let v4009 = v4005 & 0x1_u8;
        let v4010 = v3969 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4006 == 1;
        end.nzcv.z = v4007 == 1;
        end.nzcv.c = v4008 == 1;
        end.nzcv.v = v4009 == 1;
        set(&mut end, 0, v4010);
        return Some(end);
    }
    None
}

/// ADDS_64S_addsub_ext
fn wab223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957;
        let v3959 = x(cpu, 2);
        let v3965 = (v3959 & 0xffff_u64) << 4;
        let v3970 = (v3958 as u128).wrapping_add((v3965 as u128));
        let v3978 = (v3970 as u64) == 0x0_u64;
        let v3983 = ((v3970 as u64) as u128) == v3970;
        let v4006 = (((((((((v3970 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3978) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3983) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u64) as u128), 64) as u128) == (signed((v3958 as u128), 64) as u128).wrapping_add((signed((v3965 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4007 = (v4006 >> 3) & 0x1_u8;
        let v4008 = (v4006 >> 2) & 0x1_u8;
        let v4009 = (v4006 >> 1) & 0x1_u8;
        let v4010 = v4006 & 0x1_u8;
        let v4011 = v3970 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4007 == 1;
        end.nzcv.z = v4008 == 1;
        end.nzcv.c = v4009 == 1;
        end.nzcv.v = v4010 == 1;
        set(&mut end, 0, v4011);
        return Some(end);
    }
    None
}

/// ADDS_64S_addsub_imm
fn wb1000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3953 = v3950 as u128;
        let v3959 = (v3953 as u64) == 0x0_u64;
        let v3964 = ((v3953 as u64) as u128) == v3953;
        let v3987 = (((((((((v3953 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3959) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3964) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3953 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3988 = (v3987 >> 3) & 0x1_u8;
        let v3989 = (v3987 >> 2) & 0x1_u8;
        let v3990 = (v3987 >> 1) & 0x1_u8;
        let v3991 = v3987 & 0x1_u8;
        let v3992 = v3953 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3988 == 1;
        end.nzcv.z = v3989 == 1;
        end.nzcv.c = v3990 == 1;
        end.nzcv.v = v3991 == 1;
        set(&mut end, 0, v3992);
        return Some(end);
    }
    None
}

/// ADDS_64S_addsub_imm
fn wb1333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3954 = (v3950 as u128).wrapping_add(0xccc_u128);
        let v3961 = (v3954 as u64) == 0x0_u64;
        let v3966 = ((v3954 as u64) as u128) == v3954;
        let v3989 = (((((((((v3954 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3961) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3966) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3954 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128).wrapping_add(0xccc_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3990 = (v3989 >> 3) & 0x1_u8;
        let v3991 = (v3989 >> 2) & 0x1_u8;
        let v3992 = (v3989 >> 1) & 0x1_u8;
        let v3993 = v3989 & 0x1_u8;
        let v3994 = v3954 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3990 == 1;
        end.nzcv.z = v3991 == 1;
        end.nzcv.c = v3992 == 1;
        end.nzcv.v = v3993 == 1;
        set(&mut end, 0, v3994);
        return Some(end);
    }
    None
}

/// ADDS_64S_addsub_imm
fn wb17ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3954 = (v3950 as u128).wrapping_add(0xfff000_u128);
        let v3961 = (v3954 as u64) == 0x0_u64;
        let v3966 = ((v3954 as u64) as u128) == v3954;
        let v3989 = (((((((((v3954 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3961) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3966) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3954 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128).wrapping_add(0xfff000_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3990 = (v3989 >> 3) & 0x1_u8;
        let v3991 = (v3989 >> 2) & 0x1_u8;
        let v3992 = (v3989 >> 1) & 0x1_u8;
        let v3993 = v3989 & 0x1_u8;
        let v3994 = v3954 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3990 == 1;
        end.nzcv.z = v3991 == 1;
        end.nzcv.c = v3992 == 1;
        end.nzcv.v = v3993 == 1;
        set(&mut end, 0, v3994);
        return Some(end);
    }
    None
}

/// ADDS_64_addsub_shift
fn wab020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3955 = x(cpu, 2);
        let v3956 = v3955;
        let v3961 = (v3954 as u128).wrapping_add((v3956 as u128));
        let v3969 = (v3961 as u64) == 0x0_u64;
        let v3974 = ((v3961 as u64) as u128) == v3961;
        let v3997 = (((((((((v3961 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3969) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3974) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3961 as u64) as u128), 64) as u128) == (signed((v3954 as u128), 64) as u128).wrapping_add((signed((v3956 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v3998 = (v3997 >> 3) & 0x1_u8;
        let v3999 = (v3997 >> 2) & 0x1_u8;
        let v4000 = (v3997 >> 1) & 0x1_u8;
        let v4001 = v3997 & 0x1_u8;
        let v4002 = v3961 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3998 == 1;
        end.nzcv.z = v3999 == 1;
        end.nzcv.c = v4000 == 1;
        end.nzcv.v = v4001 == 1;
        set(&mut end, 0, v4002);
        return Some(end);
    }
    None
}

/// ADDS_64_addsub_shift
fn wab023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3955 = x(cpu, 2);
        let v3957 = v3955 << 12;
        let v3962 = (v3954 as u128).wrapping_add((v3957 as u128));
        let v3970 = (v3962 as u64) == 0x0_u64;
        let v3975 = ((v3962 as u64) as u128) == v3962;
        let v3998 = (((((((((v3962 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3970) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3975) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3962 as u64) as u128), 64) as u128) == (signed((v3954 as u128), 64) as u128).wrapping_add((signed((v3957 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v3999 = (v3998 >> 3) & 0x1_u8;
        let v4000 = (v3998 >> 2) & 0x1_u8;
        let v4001 = (v3998 >> 1) & 0x1_u8;
        let v4002 = v3998 & 0x1_u8;
        let v4003 = v3962 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3999 == 1;
        end.nzcv.z = v4000 == 1;
        end.nzcv.c = v4001 == 1;
        end.nzcv.v = v4002 == 1;
        set(&mut end, 0, v4003);
        return Some(end);
    }
    None
}

/// SUBS_32S_addsub_ext
fn w6b220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957 as u32;
        let v3959 = x(cpu, 2);
        let v3967 = !((v3959 as u32) & 0xff_u32);
        let v3971 = (v3958 as u128).wrapping_add((v3967 as u128)).wrapping_add(0x1_u128);
        let v3980 = (v3971 as u32) == 0x0_u32;
        let v3985 = ((v3971 as u32) as u128) == v3971;
        let v4008 = (((((((((v3971 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u32) as u128), 32) as u128) == (signed((v3958 as u128), 32) as u128).wrapping_add((signed((v3967 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let v4013 = (v3971 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        set(&mut end, 0, v4013);
        return Some(end);
    }
    None
}

/// SUBS_32S_addsub_ext
fn w6b223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957 as u32;
        let v3959 = x(cpu, 2);
        let v3968 = !(((v3959 as u32) & 0xffff_u32) << 4);
        let v3972 = (v3958 as u128).wrapping_add((v3968 as u128)).wrapping_add(0x1_u128);
        let v3981 = (v3972 as u32) == 0x0_u32;
        let v3986 = ((v3972 as u32) as u128) == v3972;
        let v4009 = (((((((((v3972 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3981) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3986) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u32) as u128), 32) as u128) == (signed((v3958 as u128), 32) as u128).wrapping_add((signed((v3968 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4010 = (v4009 >> 3) & 0x1_u8;
        let v4011 = (v4009 >> 2) & 0x1_u8;
        let v4012 = (v4009 >> 1) & 0x1_u8;
        let v4013 = v4009 & 0x1_u8;
        let v4014 = (v3972 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4010 == 1;
        end.nzcv.z = v4011 == 1;
        end.nzcv.c = v4012 == 1;
        end.nzcv.v = v4013 == 1;
        set(&mut end, 0, v4014);
        return Some(end);
    }
    None
}

/// SUBS_32S_addsub_imm
fn w71000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3955 = (v3950 as u128).wrapping_add(0xffffffff_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u32) == 0x0_u32;
        let v3968 = ((v3955 as u32) as u128) == v3955;
        let v3991 = (((((((((v3955 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128).wrapping_add(0xffffffffffffffffffffffffffffffff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = (v3955 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_32S_addsub_imm
fn w71333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3955 = (v3950 as u128).wrapping_add(0xfffff333_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u32) == 0x0_u32;
        let v3968 = ((v3955 as u32) as u128) == v3955;
        let v3991 = (((((((((v3955 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128).wrapping_add(0xfffffffffffffffffffffffffffff333_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = (v3955 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_32S_addsub_imm
fn w717ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949 as u32;
        let v3955 = (v3950 as u128).wrapping_add(0xff000fff_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u32) == 0x0_u32;
        let v3968 = ((v3955 as u32) as u128) == v3955;
        let v3991 = (((((((((v3955 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u32) as u128), 32) as u128) == (signed((v3950 as u128), 32) as u128).wrapping_add(0xffffffffffffffffffffffffff000fff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = (v3955 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_32_addsub_shift
fn w6b020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953 as u32;
        let v3955 = x(cpu, 2);
        let v3959 = !(v3955 as u32);
        let v3963 = (v3954 as u128).wrapping_add((v3959 as u128)).wrapping_add(0x1_u128);
        let v3972 = (v3963 as u32) == 0x0_u32;
        let v3977 = ((v3963 as u32) as u128) == v3963;
        let v4000 = (((((((((v3963 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3972) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3977) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3963 as u32) as u128), 32) as u128) == (signed((v3954 as u128), 32) as u128).wrapping_add((signed((v3959 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4001 = (v4000 >> 3) & 0x1_u8;
        let v4002 = (v4000 >> 2) & 0x1_u8;
        let v4003 = (v4000 >> 1) & 0x1_u8;
        let v4004 = v4000 & 0x1_u8;
        let v4005 = (v3963 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4001 == 1;
        end.nzcv.z = v4002 == 1;
        end.nzcv.c = v4003 == 1;
        end.nzcv.v = v4004 == 1;
        set(&mut end, 0, v4005);
        return Some(end);
    }
    None
}

/// SUBS_32_addsub_shift
fn w6b023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953 as u32;
        let v3955 = x(cpu, 2);
        let v3960 = !((v3955 as u32) << 12);
        let v3964 = (v3954 as u128).wrapping_add((v3960 as u128)).wrapping_add(0x1_u128);
        let v3973 = (v3964 as u32) == 0x0_u32;
        let v3978 = ((v3964 as u32) as u128) == v3964;
        let v4001 = (((((((((v3964 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3973) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3978) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3964 as u32) as u128), 32) as u128) == (signed((v3954 as u128), 32) as u128).wrapping_add((signed((v3960 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4002 = (v4001 >> 3) & 0x1_u8;
        let v4003 = (v4001 >> 2) & 0x1_u8;
        let v4004 = (v4001 >> 1) & 0x1_u8;
        let v4005 = v4001 & 0x1_u8;
        let v4006 = (v3964 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4002 == 1;
        end.nzcv.z = v4003 == 1;
        end.nzcv.c = v4004 == 1;
        end.nzcv.v = v4005 == 1;
        set(&mut end, 0, v4006);
        return Some(end);
    }
    None
}

/// SUBS_64S_addsub_ext
fn web220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957;
        let v3959 = x(cpu, 2);
        let v3967 = !(v3959 & 0xff_u64);
        let v3971 = (v3958 as u128).wrapping_add((v3967 as u128)).wrapping_add(0x1_u128);
        let v3980 = (v3971 as u64) == 0x0_u64;
        let v3985 = ((v3971 as u64) as u128) == v3971;
        let v4008 = (((((((((v3971 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u64) as u128), 64) as u128) == (signed((v3958 as u128), 64) as u128).wrapping_add((signed((v3967 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let v4013 = v3971 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        set(&mut end, 0, v4013);
        return Some(end);
    }
    None
}

/// SUBS_64S_addsub_ext
fn web223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3957 = x(cpu, 1);
        let v3958 = v3957;
        let v3959 = x(cpu, 2);
        let v3968 = !((v3959 & 0xffff_u64) << 4);
        let v3972 = (v3958 as u128).wrapping_add((v3968 as u128)).wrapping_add(0x1_u128);
        let v3981 = (v3972 as u64) == 0x0_u64;
        let v3986 = ((v3972 as u64) as u128) == v3972;
        let v4009 = (((((((((v3972 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3981) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3986) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u64) as u128), 64) as u128) == (signed((v3958 as u128), 64) as u128).wrapping_add((signed((v3968 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4010 = (v4009 >> 3) & 0x1_u8;
        let v4011 = (v4009 >> 2) & 0x1_u8;
        let v4012 = (v4009 >> 1) & 0x1_u8;
        let v4013 = v4009 & 0x1_u8;
        let v4014 = v3972 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4010 == 1;
        end.nzcv.z = v4011 == 1;
        end.nzcv.c = v4012 == 1;
        end.nzcv.v = v4013 == 1;
        set(&mut end, 0, v4014);
        return Some(end);
    }
    None
}

/// SUBS_64S_addsub_imm
fn wf1000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3955 = (v3950 as u128).wrapping_add(0xffffffffffffffff_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u64) == 0x0_u64;
        let v3968 = ((v3955 as u64) as u128) == v3955;
        let v3991 = (((((((((v3955 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128).wrapping_add(0xffffffffffffffffffffffffffffffff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = v3955 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_64S_addsub_imm
fn wf1333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3955 = (v3950 as u128).wrapping_add(0xfffffffffffff333_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u64) == 0x0_u64;
        let v3968 = ((v3955 as u64) as u128) == v3955;
        let v3991 = (((((((((v3955 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128).wrapping_add(0xfffffffffffffffffffffffffffff333_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = v3955 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_64S_addsub_imm
fn wf17ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3949 = x(cpu, 1);
        let v3950 = v3949;
        let v3955 = (v3950 as u128).wrapping_add(0xffffffffff000fff_u128).wrapping_add(0x1_u128);
        let v3963 = (v3955 as u64) == 0x0_u64;
        let v3968 = ((v3955 as u64) as u128) == v3955;
        let v3991 = (((((((((v3955 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3963) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3968) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3955 as u64) as u128), 64) as u128) == (signed((v3950 as u128), 64) as u128).wrapping_add(0xffffffffffffffffffffffffff000fff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v3992 = (v3991 >> 3) & 0x1_u8;
        let v3993 = (v3991 >> 2) & 0x1_u8;
        let v3994 = (v3991 >> 1) & 0x1_u8;
        let v3995 = v3991 & 0x1_u8;
        let v3996 = v3955 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3992 == 1;
        end.nzcv.z = v3993 == 1;
        end.nzcv.c = v3994 == 1;
        end.nzcv.v = v3995 == 1;
        set(&mut end, 0, v3996);
        return Some(end);
    }
    None
}

/// SUBS_64_addsub_shift
fn web020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3955 = x(cpu, 2);
        let v3959 = !v3955;
        let v3963 = (v3954 as u128).wrapping_add((v3959 as u128)).wrapping_add(0x1_u128);
        let v3972 = (v3963 as u64) == 0x0_u64;
        let v3977 = ((v3963 as u64) as u128) == v3963;
        let v4000 = (((((((((v3963 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3972) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3977) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3963 as u64) as u128), 64) as u128) == (signed((v3954 as u128), 64) as u128).wrapping_add((signed((v3959 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4001 = (v4000 >> 3) & 0x1_u8;
        let v4002 = (v4000 >> 2) & 0x1_u8;
        let v4003 = (v4000 >> 1) & 0x1_u8;
        let v4004 = v4000 & 0x1_u8;
        let v4005 = v3963 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4001 == 1;
        end.nzcv.z = v4002 == 1;
        end.nzcv.c = v4003 == 1;
        end.nzcv.v = v4004 == 1;
        set(&mut end, 0, v4005);
        return Some(end);
    }
    None
}

/// SUBS_64_addsub_shift
fn web023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3955 = x(cpu, 2);
        let v3960 = !(v3955 << 12);
        let v3964 = (v3954 as u128).wrapping_add((v3960 as u128)).wrapping_add(0x1_u128);
        let v3973 = (v3964 as u64) == 0x0_u64;
        let v3978 = ((v3964 as u64) as u128) == v3964;
        let v4001 = (((((((((v3964 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3973) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3978) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3964 as u64) as u128), 64) as u128) == (signed((v3954 as u128), 64) as u128).wrapping_add((signed((v3960 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4002 = (v4001 >> 3) & 0x1_u8;
        let v4003 = (v4001 >> 2) & 0x1_u8;
        let v4004 = (v4001 >> 1) & 0x1_u8;
        let v4005 = v4001 & 0x1_u8;
        let v4006 = v3964 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4002 == 1;
        end.nzcv.z = v4003 == 1;
        end.nzcv.c = v4004 == 1;
        end.nzcv.v = v4005 == 1;
        set(&mut end, 0, v4006);
        return Some(end);
    }
    None
}

/// ADCS_32_addsub_carry
fn w3a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3949 = v3948 as u32;
        let v3950 = x(cpu, 2);
        let v3951 = v3950 as u32;
        let v569 = u8::from(cpu.nzcv.c);
        let v3959 = (v3949 as u128).wrapping_add((v3951 as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128));
        let v3971 = (v3959 as u32) == 0x0_u32;
        let v3976 = ((v3959 as u32) as u128) == v3959;
        let v3999 = (((((((((v3959 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3971) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3976) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3959 as u32) as u128), 32) as u128) == (signed((v3949 as u128), 32) as u128).wrapping_add((signed((v3951 as u128), 32) as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4000 = (v3999 >> 3) & 0x1_u8;
        let v4001 = (v3999 >> 2) & 0x1_u8;
        let v4002 = (v3999 >> 1) & 0x1_u8;
        let v4003 = v3999 & 0x1_u8;
        let v4004 = (v3959 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4000 == 1;
        end.nzcv.z = v4001 == 1;
        end.nzcv.c = v4002 == 1;
        end.nzcv.v = v4003 == 1;
        set(&mut end, 0, v4004);
        return Some(end);
    }
    None
}

/// ADCS_64_addsub_carry
fn wba020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3949 = v3948;
        let v3950 = x(cpu, 2);
        let v3951 = v3950;
        let v569 = u8::from(cpu.nzcv.c);
        let v3959 = (v3949 as u128).wrapping_add((v3951 as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128));
        let v3971 = (v3959 as u64) == 0x0_u64;
        let v3976 = ((v3959 as u64) as u128) == v3959;
        let v3999 = (((((((((v3959 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3971) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3976) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3959 as u64) as u128), 64) as u128) == (signed((v3949 as u128), 64) as u128).wrapping_add((signed((v3951 as u128), 64) as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4000 = (v3999 >> 3) & 0x1_u8;
        let v4001 = (v3999 >> 2) & 0x1_u8;
        let v4002 = (v3999 >> 1) & 0x1_u8;
        let v4003 = v3999 & 0x1_u8;
        let v4004 = v3959 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4000 == 1;
        end.nzcv.z = v4001 == 1;
        end.nzcv.c = v4002 == 1;
        end.nzcv.v = v4003 == 1;
        set(&mut end, 0, v4004);
        return Some(end);
    }
    None
}

/// ADC_32_addsub_carry
fn w1a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3950 = x(cpu, 2);
        let v569 = u8::from(cpu.nzcv.c);
        let v4000 = (v3948 as u32).wrapping_add((v3950 as u32)).wrapping_add(((signed((((v569 as u128) as u64) as u128), 64) as u128) as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4000);
        return Some(end);
    }
    None
}

/// ADC_64_addsub_carry
fn w9a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3950 = x(cpu, 2);
        let v569 = u8::from(cpu.nzcv.c);
        let v4000 = v3948.wrapping_add(v3950).wrapping_add(((v569 as u128) as u64));
        let mut end = *cpu;
        set(&mut end, 0, v4000);
        return Some(end);
    }
    None
}

/// SBCS_32_addsub_carry
fn w7a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3949 = v3948 as u32;
        let v3950 = x(cpu, 2);
        let v3953 = !(v3950 as u32);
        let v569 = u8::from(cpu.nzcv.c);
        let v3960 = (v3949 as u128).wrapping_add((v3953 as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128));
        let v3972 = (v3960 as u32) == 0x0_u32;
        let v3977 = ((v3960 as u32) as u128) == v3960;
        let v4000 = (((((((((v3960 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3972) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3977) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3960 as u32) as u128), 32) as u128) == (signed((v3949 as u128), 32) as u128).wrapping_add((signed((v3953 as u128), 32) as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4001 = (v4000 >> 3) & 0x1_u8;
        let v4002 = (v4000 >> 2) & 0x1_u8;
        let v4003 = (v4000 >> 1) & 0x1_u8;
        let v4004 = v4000 & 0x1_u8;
        let v4005 = (v3960 as u32) as u64;
        let mut end = *cpu;
        end.nzcv.n = v4001 == 1;
        end.nzcv.z = v4002 == 1;
        end.nzcv.c = v4003 == 1;
        end.nzcv.v = v4004 == 1;
        set(&mut end, 0, v4005);
        return Some(end);
    }
    None
}

/// SBCS_64_addsub_carry
fn wfa020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3949 = v3948;
        let v3950 = x(cpu, 2);
        let v3953 = !v3950;
        let v569 = u8::from(cpu.nzcv.c);
        let v3960 = (v3949 as u128).wrapping_add((v3953 as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128));
        let v3972 = (v3960 as u64) == 0x0_u64;
        let v3977 = ((v3960 as u64) as u128) == v3960;
        let v4000 = (((((((((v3960 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3972) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3977) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3960 as u64) as u128), 64) as u128) == (signed((v3949 as u128), 64) as u128).wrapping_add((signed((v3953 as u128), 64) as u128)).wrapping_add((signed((((v569 as u128) as u64) as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4001 = (v4000 >> 3) & 0x1_u8;
        let v4002 = (v4000 >> 2) & 0x1_u8;
        let v4003 = (v4000 >> 1) & 0x1_u8;
        let v4004 = v4000 & 0x1_u8;
        let v4005 = v3960 as u64;
        let mut end = *cpu;
        end.nzcv.n = v4001 == 1;
        end.nzcv.z = v4002 == 1;
        end.nzcv.c = v4003 == 1;
        end.nzcv.v = v4004 == 1;
        set(&mut end, 0, v4005);
        return Some(end);
    }
    None
}

/// SBC_32_addsub_carry
fn w5a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3950 = x(cpu, 2);
        let v569 = u8::from(cpu.nzcv.c);
        let v4001 = (v3948 as u32).wrapping_add((!(v3950 as u32))).wrapping_add(((signed((((v569 as u128) as u64) as u128), 64) as u128) as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4001);
        return Some(end);
    }
    None
}

/// SBC_64_addsub_carry
fn wda020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3948 = x(cpu, 1);
        let v3950 = x(cpu, 2);
        let v569 = u8::from(cpu.nzcv.c);
        let v4001 = v3948.wrapping_add((!v3950)).wrapping_add(((v569 as u128) as u64));
        let mut end = *cpu;
        set(&mut end, 0, v4001);
        return Some(end);
    }
    None
}

/// AND_32_log_imm
fn w12000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) & 0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// AND_32_log_imm
fn w12333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) & 0x3ffe000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// AND_32_log_shift
fn w0a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = ((v3961 as u32) & (v3963 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// AND_32_log_shift
fn w0a023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) & ((v3963 as u32) << 12)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// AND_64_log_imm
fn w92000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 & 0x100000001_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// AND_64_log_imm
fn w92333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 & 0x3ffe00003ffe000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// AND_64_log_shift
fn w8a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 & v3963;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// AND_64_log_shift
fn w8a023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 & (v3963 << 12);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// AND_64_log_shift
fn w8ac2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3970 = v3961 & ((v3964 >> 63) | (v3964 << 1));
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// BIC_32_log_shift
fn w0a220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) & (!(v3963 as u32))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// BIC_32_log_shift
fn w0a223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = ((v3961 as u32) & (!((v3963 as u32) << 12))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// BIC_64_log_shift
fn w8a220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 & (!v3963);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// BIC_64_log_shift
fn w8a223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = v3961 & (!(v3963 << 12));
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// BIC_64_log_shift
fn w8ae2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3971 = v3961 & (!((v3964 >> 63) | (v3964 << 1)));
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// EON_32_log_shift
fn w4a220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) ^ (!(v3963 as u32))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// EON_32_log_shift
fn w4a223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = ((v3961 as u32) ^ (!((v3963 as u32) << 12))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// EON_64_log_shift
fn wca220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 ^ (!v3963);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// EON_64_log_shift
fn wca223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = v3961 ^ (!(v3963 << 12));
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// EON_64_log_shift
fn wcae2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3971 = v3961 ^ (!((v3964 >> 63) | (v3964 << 1)));
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// EOR_32_log_imm
fn w52000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) ^ 0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// EOR_32_log_imm
fn w52333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) ^ 0x3ffe000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// EOR_32_log_shift
fn w4a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = ((v3961 as u32) ^ (v3963 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// EOR_32_log_shift
fn w4a023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) ^ ((v3963 as u32) << 12)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// EOR_64_log_imm
fn wd2000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 ^ 0x100000001_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// EOR_64_log_imm
fn wd2333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 ^ 0x3ffe00003ffe000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// EOR_64_log_shift
fn wca020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 ^ v3963;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// EOR_64_log_shift
fn wca023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 ^ (v3963 << 12);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// EOR_64_log_shift
fn wcac2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3970 = v3961 ^ ((v3964 >> 63) | (v3964 << 1));
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ORN_32_log_shift
fn w2a220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) | (!(v3963 as u32))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// ORN_32_log_shift
fn w2a223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = ((v3961 as u32) | (!((v3963 as u32) << 12))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// ORN_64_log_shift
fn waa220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 | (!v3963);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// ORN_64_log_shift
fn waa223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3969 = v3961 | (!(v3963 << 12));
        let mut end = *cpu;
        set(&mut end, 0, v3969);
        return Some(end);
    }
    None
}

/// ORN_64_log_shift
fn waae2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3971 = v3961 | (!((v3964 >> 63) | (v3964 << 1)));
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// ORR_32_log_imm
fn w32000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) | 0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// ORR_32_log_imm
fn w32333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = ((v3958 as u32) | 0x3ffe000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// ORR_32_log_shift
fn w2a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = ((v3961 as u32) | (v3963 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// ORR_32_log_shift
fn w2a023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = ((v3961 as u32) | ((v3963 as u32) << 12)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// ORR_64_log_imm
fn wb2000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 | 0x100000001_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// ORR_64_log_imm
fn wb2333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3961 = v3958 | 0x3ffe00003ffe000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// ORR_64_log_shift
fn waa020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 | v3963;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// ORR_64_log_shift
fn waa023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 | (v3963 << 12);
        let mut end = *cpu;
        set(&mut end, 0, v3968);
        return Some(end);
    }
    None
}

/// ORR_64_log_shift
fn waac2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3970 = v3961 | ((v3964 >> 63) | (v3964 << 1));
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ANDS_32S_log_imm
fn w72000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = (v3958 as u32) & 0x1_u32;
        let v3963 = v3960 == 0x0_u32;
        if !v3963 { break 'path; }
        let v3965 = ((((((v3960 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = (v3958 as u32) & 0x1_u32;
        let v3963 = v3960 == 0x0_u32;
        if !(!v3963) { break 'path; }
        let v3965 = ((((((v3960 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ANDS_32S_log_imm
fn w72333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = (v3958 as u32) & 0x3ffe000_u32;
        let v3963 = v3960 == 0x0_u32;
        if !v3963 { break 'path; }
        let v3965 = ((((((v3960 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = (v3958 as u32) & 0x3ffe000_u32;
        let v3963 = v3960 == 0x0_u32;
        if !(!v3963) { break 'path; }
        let v3965 = ((((((v3960 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ANDS_32_log_shift
fn w6a020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3966 = (v3961 as u32) & (v3963 as u32);
        let v3969 = v3966 == 0x0_u32;
        if !v3969 { break 'path; }
        let v3971 = ((((((v3966 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3972 = (v3971 >> 3) & 0x1_u8;
        let v3973 = (v3971 >> 2) & 0x1_u8;
        let v3974 = (v3971 >> 1) & 0x1_u8;
        let v3975 = v3971 & 0x1_u8;
        let v3976 = v3966 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3972 == 1;
        end.nzcv.z = v3973 == 1;
        end.nzcv.c = v3974 == 1;
        end.nzcv.v = v3975 == 1;
        set(&mut end, 0, v3976);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3966 = (v3961 as u32) & (v3963 as u32);
        let v3969 = v3966 == 0x0_u32;
        if !(!v3969) { break 'path; }
        let v3971 = ((((((v3966 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3972 = (v3971 >> 3) & 0x1_u8;
        let v3973 = (v3971 >> 2) & 0x1_u8;
        let v3974 = (v3971 >> 1) & 0x1_u8;
        let v3975 = v3971 & 0x1_u8;
        let v3976 = v3966 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3972 == 1;
        end.nzcv.z = v3973 == 1;
        end.nzcv.c = v3974 == 1;
        end.nzcv.v = v3975 == 1;
        set(&mut end, 0, v3976);
        return Some(end);
    }
    None
}

/// ANDS_32_log_shift
fn w6a023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = (v3961 as u32) & ((v3963 as u32) << 12);
        let v3970 = v3967 == 0x0_u32;
        if !v3970 { break 'path; }
        let v3972 = ((((((v3967 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = (v3961 as u32) & ((v3963 as u32) << 12);
        let v3970 = v3967 == 0x0_u32;
        if !(!v3970) { break 'path; }
        let v3972 = ((((((v3967 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    None
}

/// ANDS_64S_log_imm
fn wf2000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = v3958 & 0x100000001_u64;
        let v3963 = v3960 == 0x0_u64;
        if !v3963 { break 'path; }
        let v3965 = ((((((v3960 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = v3958 & 0x100000001_u64;
        let v3963 = v3960 == 0x0_u64;
        if !(!v3963) { break 'path; }
        let v3965 = ((((((v3960 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ANDS_64S_log_imm
fn wf2333020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = v3958 & 0x3ffe00003ffe000_u64;
        let v3963 = v3960 == 0x0_u64;
        if !v3963 { break 'path; }
        let v3965 = ((((((v3960 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    'path: {
        let v3958 = x(cpu, 1);
        let v3960 = v3958 & 0x3ffe00003ffe000_u64;
        let v3963 = v3960 == 0x0_u64;
        if !(!v3963) { break 'path; }
        let v3965 = ((((((v3960 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3966 = (v3965 >> 3) & 0x1_u8;
        let v3967 = (v3965 >> 2) & 0x1_u8;
        let v3968 = (v3965 >> 1) & 0x1_u8;
        let v3969 = v3965 & 0x1_u8;
        let v3970 = v3960;
        let mut end = *cpu;
        end.nzcv.n = v3966 == 1;
        end.nzcv.z = v3967 == 1;
        end.nzcv.c = v3968 == 1;
        end.nzcv.v = v3969 == 1;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ANDS_64_log_shift
fn wea020020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3966 = v3961 & v3963;
        let v3969 = v3966 == 0x0_u64;
        if !v3969 { break 'path; }
        let v3971 = ((((((v3966 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3972 = (v3971 >> 3) & 0x1_u8;
        let v3973 = (v3971 >> 2) & 0x1_u8;
        let v3974 = (v3971 >> 1) & 0x1_u8;
        let v3975 = v3971 & 0x1_u8;
        let v3976 = v3966;
        let mut end = *cpu;
        end.nzcv.n = v3972 == 1;
        end.nzcv.z = v3973 == 1;
        end.nzcv.c = v3974 == 1;
        end.nzcv.v = v3975 == 1;
        set(&mut end, 0, v3976);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3966 = v3961 & v3963;
        let v3969 = v3966 == 0x0_u64;
        if !(!v3969) { break 'path; }
        let v3971 = ((((((v3966 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3972 = (v3971 >> 3) & 0x1_u8;
        let v3973 = (v3971 >> 2) & 0x1_u8;
        let v3974 = (v3971 >> 1) & 0x1_u8;
        let v3975 = v3971 & 0x1_u8;
        let v3976 = v3966;
        let mut end = *cpu;
        end.nzcv.n = v3972 == 1;
        end.nzcv.z = v3973 == 1;
        end.nzcv.c = v3974 == 1;
        end.nzcv.v = v3975 == 1;
        set(&mut end, 0, v3976);
        return Some(end);
    }
    None
}

/// ANDS_64_log_shift
fn wea023020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 & (v3963 << 12);
        let v3970 = v3967 == 0x0_u64;
        if !v3970 { break 'path; }
        let v3972 = ((((((v3967 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 & (v3963 << 12);
        let v3970 = v3967 == 0x0_u64;
        if !(!v3970) { break 'path; }
        let v3972 = ((((((v3967 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    None
}

/// ANDS_64_log_shift
fn weac2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3969 = v3961 & ((v3964 >> 63) | (v3964 << 1));
        let v3972 = v3969 == 0x0_u64;
        if !v3972 { break 'path; }
        let v3974 = ((((((v3969 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3975 = (v3974 >> 3) & 0x1_u8;
        let v3976 = (v3974 >> 2) & 0x1_u8;
        let v3977 = (v3974 >> 1) & 0x1_u8;
        let v3978 = v3974 & 0x1_u8;
        let v3979 = v3969;
        let mut end = *cpu;
        end.nzcv.n = v3975 == 1;
        end.nzcv.z = v3976 == 1;
        end.nzcv.c = v3977 == 1;
        end.nzcv.v = v3978 == 1;
        set(&mut end, 0, v3979);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3969 = v3961 & ((v3964 >> 63) | (v3964 << 1));
        let v3972 = v3969 == 0x0_u64;
        if !(!v3972) { break 'path; }
        let v3974 = ((((((v3969 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3975 = (v3974 >> 3) & 0x1_u8;
        let v3976 = (v3974 >> 2) & 0x1_u8;
        let v3977 = (v3974 >> 1) & 0x1_u8;
        let v3978 = v3974 & 0x1_u8;
        let v3979 = v3969;
        let mut end = *cpu;
        end.nzcv.n = v3975 == 1;
        end.nzcv.z = v3976 == 1;
        end.nzcv.c = v3977 == 1;
        end.nzcv.v = v3978 == 1;
        set(&mut end, 0, v3979);
        return Some(end);
    }
    None
}

/// BICS_32_log_shift
fn w6a220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = (v3961 as u32) & (!(v3963 as u32));
        let v3970 = v3967 == 0x0_u32;
        if !v3970 { break 'path; }
        let v3972 = ((((((v3967 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = (v3961 as u32) & (!(v3963 as u32));
        let v3970 = v3967 == 0x0_u32;
        if !(!v3970) { break 'path; }
        let v3972 = ((((((v3967 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    None
}

/// BICS_32_log_shift
fn w6a223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = (v3961 as u32) & (!((v3963 as u32) << 12));
        let v3971 = v3968 == 0x0_u32;
        if !v3971 { break 'path; }
        let v3973 = ((((((v3968 >> 31) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3974 = (v3973 >> 3) & 0x1_u8;
        let v3975 = (v3973 >> 2) & 0x1_u8;
        let v3976 = (v3973 >> 1) & 0x1_u8;
        let v3977 = v3973 & 0x1_u8;
        let v3978 = v3968 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3974 == 1;
        end.nzcv.z = v3975 == 1;
        end.nzcv.c = v3976 == 1;
        end.nzcv.v = v3977 == 1;
        set(&mut end, 0, v3978);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = (v3961 as u32) & (!((v3963 as u32) << 12));
        let v3971 = v3968 == 0x0_u32;
        if !(!v3971) { break 'path; }
        let v3973 = ((((((v3968 >> 31) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3974 = (v3973 >> 3) & 0x1_u8;
        let v3975 = (v3973 >> 2) & 0x1_u8;
        let v3976 = (v3973 >> 1) & 0x1_u8;
        let v3977 = v3973 & 0x1_u8;
        let v3978 = v3968 as u64;
        let mut end = *cpu;
        end.nzcv.n = v3974 == 1;
        end.nzcv.z = v3975 == 1;
        end.nzcv.c = v3976 == 1;
        end.nzcv.v = v3977 == 1;
        set(&mut end, 0, v3978);
        return Some(end);
    }
    None
}

/// BICS_64_log_shift
fn wea220020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 & (!v3963);
        let v3970 = v3967 == 0x0_u64;
        if !v3970 { break 'path; }
        let v3972 = ((((((v3967 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3967 = v3961 & (!v3963);
        let v3970 = v3967 == 0x0_u64;
        if !(!v3970) { break 'path; }
        let v3972 = ((((((v3967 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3973 = (v3972 >> 3) & 0x1_u8;
        let v3974 = (v3972 >> 2) & 0x1_u8;
        let v3975 = (v3972 >> 1) & 0x1_u8;
        let v3976 = v3972 & 0x1_u8;
        let v3977 = v3967;
        let mut end = *cpu;
        end.nzcv.n = v3973 == 1;
        end.nzcv.z = v3974 == 1;
        end.nzcv.c = v3975 == 1;
        end.nzcv.v = v3976 == 1;
        set(&mut end, 0, v3977);
        return Some(end);
    }
    None
}

/// BICS_64_log_shift
fn wea223020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 & (!(v3963 << 12));
        let v3971 = v3968 == 0x0_u64;
        if !v3971 { break 'path; }
        let v3973 = ((((((v3968 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3974 = (v3973 >> 3) & 0x1_u8;
        let v3975 = (v3973 >> 2) & 0x1_u8;
        let v3976 = (v3973 >> 1) & 0x1_u8;
        let v3977 = v3973 & 0x1_u8;
        let v3978 = v3968;
        let mut end = *cpu;
        end.nzcv.n = v3974 == 1;
        end.nzcv.z = v3975 == 1;
        end.nzcv.c = v3976 == 1;
        end.nzcv.v = v3977 == 1;
        set(&mut end, 0, v3978);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3968 = v3961 & (!(v3963 << 12));
        let v3971 = v3968 == 0x0_u64;
        if !(!v3971) { break 'path; }
        let v3973 = ((((((v3968 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3974 = (v3973 >> 3) & 0x1_u8;
        let v3975 = (v3973 >> 2) & 0x1_u8;
        let v3976 = (v3973 >> 1) & 0x1_u8;
        let v3977 = v3973 & 0x1_u8;
        let v3978 = v3968;
        let mut end = *cpu;
        end.nzcv.n = v3974 == 1;
        end.nzcv.z = v3975 == 1;
        end.nzcv.c = v3976 == 1;
        end.nzcv.v = v3977 == 1;
        set(&mut end, 0, v3978);
        return Some(end);
    }
    None
}

/// BICS_64_log_shift
fn weae2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3970 = v3961 & (!((v3964 >> 63) | (v3964 << 1)));
        let v3973 = v3970 == 0x0_u64;
        if !v3973 { break 'path; }
        let v3975 = ((((((v3970 >> 63) as u8) & 0x1_u8) << 1) | 0x1_u8) << 2) | 0x0_u8;
        let v3976 = (v3975 >> 3) & 0x1_u8;
        let v3977 = (v3975 >> 2) & 0x1_u8;
        let v3978 = (v3975 >> 1) & 0x1_u8;
        let v3979 = v3975 & 0x1_u8;
        let v3980 = v3970;
        let mut end = *cpu;
        end.nzcv.n = v3976 == 1;
        end.nzcv.z = v3977 == 1;
        end.nzcv.c = v3978 == 1;
        end.nzcv.v = v3979 == 1;
        set(&mut end, 0, v3980);
        return Some(end);
    }
    'path: {
        let v3961 = x(cpu, 1);
        let v3963 = x(cpu, 2);
        let v3964 = v3963;
        let v3970 = v3961 & (!((v3964 >> 63) | (v3964 << 1)));
        let v3973 = v3970 == 0x0_u64;
        if !(!v3973) { break 'path; }
        let v3975 = ((((((v3970 >> 63) as u8) & 0x1_u8) << 1) | 0x0_u8) << 2) | 0x0_u8;
        let v3976 = (v3975 >> 3) & 0x1_u8;
        let v3977 = (v3975 >> 2) & 0x1_u8;
        let v3978 = (v3975 >> 1) & 0x1_u8;
        let v3979 = v3975 & 0x1_u8;
        let v3980 = v3970;
        let mut end = *cpu;
        end.nzcv.n = v3976 == 1;
        end.nzcv.z = v3977 == 1;
        end.nzcv.c = v3978 == 1;
        end.nzcv.v = v3979 == 1;
        set(&mut end, 0, v3980);
        return Some(end);
    }
    None
}

/// BFM_32M_bitfield
fn w33000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 0);
        let v3952 = v3951 as u32;
        let v3953 = x(cpu, 1);
        let v3961 = ((v3952 & 0xfffffffe_u32) | (((v3952 & 0xfffffffe_u32) | ((v3953 as u32) & 0x1_u32)) & 0x1_u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// BFM_64M_bitfield
fn wb3400020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 0);
        let v3952 = v3951;
        let v3953 = x(cpu, 1);
        let v3961 = (v3952 & 0xfffffffffffffffe_u64) | (((v3952 & 0xfffffffffffffffe_u64) | (v3953 & 0x1_u64)) & 0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// BFM_64M_bitfield
fn wb3733020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 0);
        let v3952 = v3951;
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3964 = (v3952 & 0xfffffffffc000000_u64) | (((v3952 & 0xfffffffffc001fff_u64) | (((v3954 >> 51) | (v3954 << 13)) & 0x3ffe000_u64)) & 0x3ffffff_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3964);
        return Some(end);
    }
    None
}

/// BFM_64M_bitfield
fn wb37ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 0);
        let v3952 = v3951;
        let v3953 = x(cpu, 1);
        let v3954 = v3953;
        let v3964 = (v3952 & 0xfffffffffffffffe_u64) | ((((v3954 >> 63) | (v3954 << 1)) & 0xffffffffffffffff_u64) & 0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3964);
        return Some(end);
    }
    None
}

/// EXTR_32_extract
fn w13820020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = (((((v3947 as u32) as u64) << 32) | ((v3949 as u32) as u64)) as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// EXTR_32_extract
fn w13823020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = ((((((v3947 as u32) as u64) << 32) | ((v3949 as u32) as u64)) >> 12) as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// EXTR_32_extract
fn w13827c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = ((((((v3947 as u32) as u64) << 32) | ((v3949 as u32) as u64)) >> 31) as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// EXTR_64_extract
fn w93c20020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = (((v3947 as u128) << 64) | (v3949 as u128)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// EXTR_64_extract
fn w93c23020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = ((((v3947 as u128) << 64) | (v3949 as u128)) >> 12) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// EXTR_64_extract
fn w93c2fc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3953 = ((((v3947 as u128) << 64) | (v3949 as u128)) >> 63) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3953);
        return Some(end);
    }
    None
}

/// SBFM_32M_bitfield
fn w13000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951 as u32;
        let v3956 = (v3952 as u8) & 0x1_u8;
        let v3961 = ((((((signed((v3956 as u128), 1) as u32) & 0x7fffffff_u32) << 1) | (v3956 as u32)) & 0xfffffffe_u32) | ((v3952 & 0x1_u32) & 0x1_u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// SBFM_64M_bitfield
fn w93400020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951;
        let v3956 = (v3952 as u8) & 0x1_u8;
        let v3961 = (((((signed((v3956 as u128), 1) as u64) & 0x7fffffffffffffff_u64) << 1) | (v3956 as u64)) & 0xfffffffffffffffe_u64) | ((v3952 & 0x1_u64) & 0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// SBFM_64M_bitfield
fn w93733020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951;
        let v3959 = ((v3952 >> 12) as u8) & 0x1_u8;
        let v3964 = (((((signed((v3959 as u128), 1) as u64) & 0x7fffffffffffffff_u64) << 1) | (v3959 as u64)) & 0xfffffffffc000000_u64) | ((((v3952 >> 51) | (v3952 << 13)) & 0x3ffe000_u64) & 0x3ffffff_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3964);
        return Some(end);
    }
    None
}

/// SBFM_64M_bitfield
fn w937ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951;
        let v3959 = ((v3952 >> 63) as u8) & 0x1_u8;
        let v3964 = (((((signed((v3959 as u128), 1) as u64) & 0x7fffffffffffffff_u64) << 1) | (v3959 as u64)) & 0xfffffffffffffffe_u64) | ((((v3952 >> 63) | (v3952 << 1)) & 0xffffffffffffffff_u64) & 0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3964);
        return Some(end);
    }
    None
}

/// UBFM_32M_bitfield
fn w53000020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3957 = (((v3951 as u32) & 0x1_u32) & 0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3957);
        return Some(end);
    }
    None
}

/// UBFM_64M_bitfield
fn wd3400020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3957 = (v3951 & 0x1_u64) & 0x1_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3957);
        return Some(end);
    }
    None
}

/// UBFM_64M_bitfield
fn wd3733020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951;
        let v3960 = (((v3952 >> 51) | (v3952 << 13)) & 0x3ffe000_u64) & 0x3ffffff_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// UBFM_64M_bitfield
fn wd37ffc20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3951 = x(cpu, 1);
        let v3952 = v3951;
        let v3960 = (((v3952 >> 63) | (v3952 << 1)) & 0xffffffffffffffff_u64) & 0x1_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// MOVK_32_movewide
fn w72800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = ((v3956 as u32) & 0xffff0000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVK_32_movewide
fn w72b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = (((v3956 as u32) & 0xffff_u32) | 0x99990000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVK_32_movewide
fn w72bfffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = (((v3956 as u32) & 0xffff_u32) | 0xffff0000_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVK_64_movewide
fn wf2800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = v3956 & 0xffffffffffff0000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVK_64_movewide
fn wf2b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = (v3956 & 0xffffffff0000ffff_u64) | 0x99990000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVK_64_movewide
fn wf2ffffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3956 = x(cpu, 0);
        let v3959 = (v3956 & 0xffffffffffff_u64) | 0xffff000000000000_u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// MOVN_32_movewide
fn w12800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffffffff_u64);
        return Some(end);
    }
    None
}

/// MOVN_32_movewide
fn w12b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0x6666ffff_u64);
        return Some(end);
    }
    None
}

/// MOVN_32_movewide
fn w12bfffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffff_u64);
        return Some(end);
    }
    None
}

/// MOVN_64_movewide
fn w92800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffffffffffffffff_u64);
        return Some(end);
    }
    None
}

/// MOVN_64_movewide
fn w92b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffffffff6666ffff_u64);
        return Some(end);
    }
    None
}

/// MOVN_64_movewide
fn w92ffffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffffffffffff_u64);
        return Some(end);
    }
    None
}

/// MOVZ_32_movewide
fn w52800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0x0_u64);
        return Some(end);
    }
    None
}

/// MOVZ_32_movewide
fn w52b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0x99990000_u64);
        return Some(end);
    }
    None
}

/// MOVZ_32_movewide
fn w52bfffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffff0000_u64);
        return Some(end);
    }
    None
}

/// MOVZ_64_movewide
fn wd2800000(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0x0_u64);
        return Some(end);
    }
    None
}

/// MOVZ_64_movewide
fn wd2b33320(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0x99990000_u64);
        return Some(end);
    }
    None
}

/// MOVZ_64_movewide
fn wd2ffffe0(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let mut end = *cpu;
        set(&mut end, 0, 0xffff000000000000_u64);
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_imm
fn w3a400820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3970 = v3969 as u128;
        let v3976 = (v3970 as u32) == 0x0_u32;
        let v3981 = ((v3970 as u32) as u128) == v3970;
        let v4004 = (((((((((v3970 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3976) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3981) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4005 = (v4004 >> 3) & 0x1_u8;
        let v4006 = (v4004 >> 2) & 0x1_u8;
        let v4007 = (v4004 >> 1) & 0x1_u8;
        let v4008 = v4004 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4005 == 1;
        end.nzcv.z = v4006 == 1;
        end.nzcv.c = v4007 == 1;
        end.nzcv.v = v4008 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_imm
fn w3a533823(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3971 = (v3969 as u128).wrapping_add(0x13_u128);
        let v3978 = (v3971 as u32) == 0x0_u32;
        let v3983 = ((v3971 as u32) as u128) == v3971;
        let v4006 = (((((((((v3971 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3978) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3983) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add(0x13_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4007 = (v4006 >> 3) & 0x1_u8;
        let v4008 = (v4006 >> 2) & 0x1_u8;
        let v4009 = (v4006 >> 1) & 0x1_u8;
        let v4010 = v4006 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4007 == 1;
        end.nzcv.z = v4008 == 1;
        end.nzcv.c = v4009 == 1;
        end.nzcv.v = v4010 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_imm
fn w3a5ff82f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967 as u32;
        let v3970 = (v3968 as u128).wrapping_add(0x1f_u128);
        let v3977 = (v3970 as u32) == 0x0_u32;
        let v3982 = ((v3970 as u32) as u128) == v3970;
        let v4005 = (((((((((v3970 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3977) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3982) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u32) as u128), 32) as u128) == (signed((v3968 as u128), 32) as u128).wrapping_add(0x1f_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4006 = (v4005 >> 3) & 0x1_u8;
        let v4007 = (v4005 >> 2) & 0x1_u8;
        let v4008 = (v4005 >> 1) & 0x1_u8;
        let v4009 = v4005 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4006 == 1;
        end.nzcv.z = v4007 == 1;
        end.nzcv.c = v4008 == 1;
        end.nzcv.v = v4009 == 1;
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_reg
fn w3a420020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3970 = x(cpu, 2);
        let v3971 = v3970 as u32;
        let v3974 = (v3969 as u128).wrapping_add((v3971 as u128));
        let v3982 = (v3974 as u32) == 0x0_u32;
        let v3987 = ((v3974 as u32) as u128) == v3974;
        let v4010 = (((((((((v3974 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3982) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3987) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3974 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add((signed((v3971 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4011 = (v4010 >> 3) & 0x1_u8;
        let v4012 = (v4010 >> 2) & 0x1_u8;
        let v4013 = (v4010 >> 1) & 0x1_u8;
        let v4014 = v4010 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4011 == 1;
        end.nzcv.z = v4012 == 1;
        end.nzcv.c = v4013 == 1;
        end.nzcv.v = v4014 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_reg
fn w3a423023(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3970 = x(cpu, 2);
        let v3971 = v3970 as u32;
        let v3974 = (v3969 as u128).wrapping_add((v3971 as u128));
        let v3982 = (v3974 as u32) == 0x0_u32;
        let v3987 = ((v3974 as u32) as u128) == v3974;
        let v4010 = (((((((((v3974 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3982) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3987) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3974 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add((signed((v3971 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4011 = (v4010 >> 3) & 0x1_u8;
        let v4012 = (v4010 >> 2) & 0x1_u8;
        let v4013 = (v4010 >> 1) & 0x1_u8;
        let v4014 = v4010 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4011 == 1;
        end.nzcv.z = v4012 == 1;
        end.nzcv.c = v4013 == 1;
        end.nzcv.v = v4014 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_32_condcmp_reg
fn w3a42f02f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967 as u32;
        let v3969 = x(cpu, 2);
        let v3970 = v3969 as u32;
        let v3973 = (v3968 as u128).wrapping_add((v3970 as u128));
        let v3981 = (v3973 as u32) == 0x0_u32;
        let v3986 = ((v3973 as u32) as u128) == v3973;
        let v4009 = (((((((((v3973 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3981) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3986) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3973 as u32) as u128), 32) as u128) == (signed((v3968 as u128), 32) as u128).wrapping_add((signed((v3970 as u128), 32) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4010 = (v4009 >> 3) & 0x1_u8;
        let v4011 = (v4009 >> 2) & 0x1_u8;
        let v4012 = (v4009 >> 1) & 0x1_u8;
        let v4013 = v4009 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4010 == 1;
        end.nzcv.z = v4011 == 1;
        end.nzcv.c = v4012 == 1;
        end.nzcv.v = v4013 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_imm
fn wba400820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3970 = v3969 as u128;
        let v3976 = (v3970 as u64) == 0x0_u64;
        let v3981 = ((v3970 as u64) as u128) == v3970;
        let v4004 = (((((((((v3970 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3976) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3981) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4005 = (v4004 >> 3) & 0x1_u8;
        let v4006 = (v4004 >> 2) & 0x1_u8;
        let v4007 = (v4004 >> 1) & 0x1_u8;
        let v4008 = v4004 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4005 == 1;
        end.nzcv.z = v4006 == 1;
        end.nzcv.c = v4007 == 1;
        end.nzcv.v = v4008 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_imm
fn wba533823(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3971 = (v3969 as u128).wrapping_add(0x13_u128);
        let v3978 = (v3971 as u64) == 0x0_u64;
        let v3983 = ((v3971 as u64) as u128) == v3971;
        let v4006 = (((((((((v3971 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3978) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3983) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add(0x13_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4007 = (v4006 >> 3) & 0x1_u8;
        let v4008 = (v4006 >> 2) & 0x1_u8;
        let v4009 = (v4006 >> 1) & 0x1_u8;
        let v4010 = v4006 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4007 == 1;
        end.nzcv.z = v4008 == 1;
        end.nzcv.c = v4009 == 1;
        end.nzcv.v = v4010 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_imm
fn wba5ff82f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967;
        let v3970 = (v3968 as u128).wrapping_add(0x1f_u128);
        let v3977 = (v3970 as u64) == 0x0_u64;
        let v3982 = ((v3970 as u64) as u128) == v3970;
        let v4005 = (((((((((v3970 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3977) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3982) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3970 as u64) as u128), 64) as u128) == (signed((v3968 as u128), 64) as u128).wrapping_add(0x1f_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4006 = (v4005 >> 3) & 0x1_u8;
        let v4007 = (v4005 >> 2) & 0x1_u8;
        let v4008 = (v4005 >> 1) & 0x1_u8;
        let v4009 = v4005 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4006 == 1;
        end.nzcv.z = v4007 == 1;
        end.nzcv.c = v4008 == 1;
        end.nzcv.v = v4009 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_reg
fn wba420020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3970 = x(cpu, 2);
        let v3971 = v3970;
        let v3974 = (v3969 as u128).wrapping_add((v3971 as u128));
        let v3982 = (v3974 as u64) == 0x0_u64;
        let v3987 = ((v3974 as u64) as u128) == v3974;
        let v4010 = (((((((((v3974 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3982) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3987) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3974 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add((signed((v3971 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4011 = (v4010 >> 3) & 0x1_u8;
        let v4012 = (v4010 >> 2) & 0x1_u8;
        let v4013 = (v4010 >> 1) & 0x1_u8;
        let v4014 = v4010 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4011 == 1;
        end.nzcv.z = v4012 == 1;
        end.nzcv.c = v4013 == 1;
        end.nzcv.v = v4014 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_reg
fn wba423023(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3970 = x(cpu, 2);
        let v3971 = v3970;
        let v3974 = (v3969 as u128).wrapping_add((v3971 as u128));
        let v3982 = (v3974 as u64) == 0x0_u64;
        let v3987 = ((v3974 as u64) as u128) == v3974;
        let v4010 = (((((((((v3974 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3982) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3987) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3974 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add((signed((v3971 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4011 = (v4010 >> 3) & 0x1_u8;
        let v4012 = (v4010 >> 2) & 0x1_u8;
        let v4013 = (v4010 >> 1) & 0x1_u8;
        let v4014 = v4010 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4011 == 1;
        end.nzcv.z = v4012 == 1;
        end.nzcv.c = v4013 == 1;
        end.nzcv.v = v4014 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMN_64_condcmp_reg
fn wba42f02f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967;
        let v3969 = x(cpu, 2);
        let v3970 = v3969;
        let v3973 = (v3968 as u128).wrapping_add((v3970 as u128));
        let v3981 = (v3973 as u64) == 0x0_u64;
        let v3986 = ((v3973 as u64) as u128) == v3973;
        let v4009 = (((((((((v3973 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3981) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3986) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3973 as u64) as u128), 64) as u128) == (signed((v3968 as u128), 64) as u128).wrapping_add((signed((v3970 as u128), 64) as u128)))) { 0x1_u8 } else { 0x0_u8 });
        let v4010 = (v4009 >> 3) & 0x1_u8;
        let v4011 = (v4009 >> 2) & 0x1_u8;
        let v4012 = (v4009 >> 1) & 0x1_u8;
        let v4013 = v4009 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4010 == 1;
        end.nzcv.z = v4011 == 1;
        end.nzcv.c = v4012 == 1;
        end.nzcv.v = v4013 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_imm
fn w7a400820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3972 = (v3969 as u128).wrapping_add(0xffffffff_u128).wrapping_add(0x1_u128);
        let v3980 = (v3972 as u32) == 0x0_u32;
        let v3985 = ((v3972 as u32) as u128) == v3972;
        let v4008 = (((((((((v3972 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add(0xffffffffffffffffffffffffffffffff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_imm
fn w7a533823(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3972 = (v3969 as u128).wrapping_add(0xffffffec_u128).wrapping_add(0x1_u128);
        let v3980 = (v3972 as u32) == 0x0_u32;
        let v3985 = ((v3972 as u32) as u128) == v3972;
        let v4008 = (((((((((v3972 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add(0xffffffffffffffffffffffffffffffec_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_imm
fn w7a5ff82f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967 as u32;
        let v3971 = (v3968 as u128).wrapping_add(0xffffffe0_u128).wrapping_add(0x1_u128);
        let v3979 = (v3971 as u32) == 0x0_u32;
        let v3984 = ((v3971 as u32) as u128) == v3971;
        let v4007 = (((((((((v3971 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3979) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3984) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u32) as u128), 32) as u128) == (signed((v3968 as u128), 32) as u128).wrapping_add(0xffffffffffffffffffffffffffffffe0_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4008 = (v4007 >> 3) & 0x1_u8;
        let v4009 = (v4007 >> 2) & 0x1_u8;
        let v4010 = (v4007 >> 1) & 0x1_u8;
        let v4011 = v4007 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4008 == 1;
        end.nzcv.z = v4009 == 1;
        end.nzcv.c = v4010 == 1;
        end.nzcv.v = v4011 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_reg
fn w7a420020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3970 = x(cpu, 2);
        let v3972 = !(v3970 as u32);
        let v3976 = (v3969 as u128).wrapping_add((v3972 as u128)).wrapping_add(0x1_u128);
        let v3985 = (v3976 as u32) == 0x0_u32;
        let v3990 = ((v3976 as u32) as u128) == v3976;
        let v4013 = (((((((((v3976 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3985) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3990) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3976 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add((signed((v3972 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4014 = (v4013 >> 3) & 0x1_u8;
        let v4015 = (v4013 >> 2) & 0x1_u8;
        let v4016 = (v4013 >> 1) & 0x1_u8;
        let v4017 = v4013 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4014 == 1;
        end.nzcv.z = v4015 == 1;
        end.nzcv.c = v4016 == 1;
        end.nzcv.v = v4017 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_reg
fn w7a423023(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968 as u32;
        let v3970 = x(cpu, 2);
        let v3972 = !(v3970 as u32);
        let v3976 = (v3969 as u128).wrapping_add((v3972 as u128)).wrapping_add(0x1_u128);
        let v3985 = (v3976 as u32) == 0x0_u32;
        let v3990 = ((v3976 as u32) as u128) == v3976;
        let v4013 = (((((((((v3976 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3985) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3990) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3976 as u32) as u128), 32) as u128) == (signed((v3969 as u128), 32) as u128).wrapping_add((signed((v3972 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4014 = (v4013 >> 3) & 0x1_u8;
        let v4015 = (v4013 >> 2) & 0x1_u8;
        let v4016 = (v4013 >> 1) & 0x1_u8;
        let v4017 = v4013 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4014 == 1;
        end.nzcv.z = v4015 == 1;
        end.nzcv.c = v4016 == 1;
        end.nzcv.v = v4017 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_32_condcmp_reg
fn w7a42f02f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967 as u32;
        let v3969 = x(cpu, 2);
        let v3971 = !(v3969 as u32);
        let v3975 = (v3968 as u128).wrapping_add((v3971 as u128)).wrapping_add(0x1_u128);
        let v3984 = (v3975 as u32) == 0x0_u32;
        let v3989 = ((v3975 as u32) as u128) == v3975;
        let v4012 = (((((((((v3975 as u32) >> 31) as u8) & 0x1_u8) << 1) | (if (!v3984) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3989) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3975 as u32) as u128), 32) as u128) == (signed((v3968 as u128), 32) as u128).wrapping_add((signed((v3971 as u128), 32) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4013 = (v4012 >> 3) & 0x1_u8;
        let v4014 = (v4012 >> 2) & 0x1_u8;
        let v4015 = (v4012 >> 1) & 0x1_u8;
        let v4016 = v4012 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4013 == 1;
        end.nzcv.z = v4014 == 1;
        end.nzcv.c = v4015 == 1;
        end.nzcv.v = v4016 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_imm
fn wfa400820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3972 = (v3969 as u128).wrapping_add(0xffffffffffffffff_u128).wrapping_add(0x1_u128);
        let v3980 = (v3972 as u64) == 0x0_u64;
        let v3985 = ((v3972 as u64) as u128) == v3972;
        let v4008 = (((((((((v3972 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add(0xffffffffffffffffffffffffffffffff_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_imm
fn wfa533823(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3972 = (v3969 as u128).wrapping_add(0xffffffffffffffec_u128).wrapping_add(0x1_u128);
        let v3980 = (v3972 as u64) == 0x0_u64;
        let v3985 = ((v3972 as u64) as u128) == v3972;
        let v4008 = (((((((((v3972 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3980) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3985) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3972 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add(0xffffffffffffffffffffffffffffffec_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4009 = (v4008 >> 3) & 0x1_u8;
        let v4010 = (v4008 >> 2) & 0x1_u8;
        let v4011 = (v4008 >> 1) & 0x1_u8;
        let v4012 = v4008 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4009 == 1;
        end.nzcv.z = v4010 == 1;
        end.nzcv.c = v4011 == 1;
        end.nzcv.v = v4012 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_imm
fn wfa5ff82f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967;
        let v3971 = (v3968 as u128).wrapping_add(0xffffffffffffffe0_u128).wrapping_add(0x1_u128);
        let v3979 = (v3971 as u64) == 0x0_u64;
        let v3984 = ((v3971 as u64) as u128) == v3971;
        let v4007 = (((((((((v3971 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3979) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3984) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3971 as u64) as u128), 64) as u128) == (signed((v3968 as u128), 64) as u128).wrapping_add(0xffffffffffffffffffffffffffffffe0_u128).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4008 = (v4007 >> 3) & 0x1_u8;
        let v4009 = (v4007 >> 2) & 0x1_u8;
        let v4010 = (v4007 >> 1) & 0x1_u8;
        let v4011 = v4007 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4008 == 1;
        end.nzcv.z = v4009 == 1;
        end.nzcv.c = v4010 == 1;
        end.nzcv.v = v4011 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_reg
fn wfa420020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !v3958 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3970 = x(cpu, 2);
        let v3972 = !v3970;
        let v3976 = (v3969 as u128).wrapping_add((v3972 as u128)).wrapping_add(0x1_u128);
        let v3985 = (v3976 as u64) == 0x0_u64;
        let v3990 = ((v3976 as u64) as u128) == v3976;
        let v4013 = (((((((((v3976 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3985) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3990) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3976 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add((signed((v3972 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4014 = (v4013 >> 3) & 0x1_u8;
        let v4015 = (v4013 >> 2) & 0x1_u8;
        let v4016 = (v4013 >> 1) & 0x1_u8;
        let v4017 = v4013 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4014 == 1;
        end.nzcv.z = v4015 == 1;
        end.nzcv.c = v4016 == 1;
        end.nzcv.v = v4017 == 1;
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3958 = v566 == 0x1_u8;
        if !(!v3958) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x0_u8 == 1;
        end.nzcv.v = 0x0_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_reg
fn wfa423023(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !v3963 { break 'path; }
        let v3968 = x(cpu, 1);
        let v3969 = v3968;
        let v3970 = x(cpu, 2);
        let v3972 = !v3970;
        let v3976 = (v3969 as u128).wrapping_add((v3972 as u128)).wrapping_add(0x1_u128);
        let v3985 = (v3976 as u64) == 0x0_u64;
        let v3990 = ((v3976 as u64) as u128) == v3976;
        let v4013 = (((((((((v3976 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3985) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3990) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3976 as u64) as u128), 64) as u128) == (signed((v3969 as u128), 64) as u128).wrapping_add((signed((v3972 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4014 = (v4013 >> 3) & 0x1_u8;
        let v4015 = (v4013 >> 2) & 0x1_u8;
        let v4016 = (v4013 >> 1) & 0x1_u8;
        let v4017 = v4013 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4014 == 1;
        end.nzcv.z = v4015 == 1;
        end.nzcv.c = v4016 == 1;
        end.nzcv.v = v4017 == 1;
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3963 = !(v569 == 0x1_u8);
        if !(!v3963) { break 'path; }
        let mut end = *cpu;
        end.nzcv.n = 0x0_u8 == 1;
        end.nzcv.z = 0x0_u8 == 1;
        end.nzcv.c = 0x1_u8 == 1;
        end.nzcv.v = 0x1_u8 == 1;
        return Some(end);
    }
    None
}

/// CCMP_64_condcmp_reg
fn wfa42f02f(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3967 = x(cpu, 1);
        let v3968 = v3967;
        let v3969 = x(cpu, 2);
        let v3971 = !v3969;
        let v3975 = (v3968 as u128).wrapping_add((v3971 as u128)).wrapping_add(0x1_u128);
        let v3984 = (v3975 as u64) == 0x0_u64;
        let v3989 = ((v3975 as u64) as u128) == v3975;
        let v4012 = (((((((((v3975 as u64) >> 63) as u8) & 0x1_u8) << 1) | (if (!v3984) { 0x0_u8 } else { 0x1_u8 })) << 1) | (if (!v3989) { 0x1_u8 } else { 0x0_u8 })) << 1) | (if (!((signed(((v3975 as u64) as u128), 64) as u128) == (signed((v3968 as u128), 64) as u128).wrapping_add((signed((v3971 as u128), 64) as u128)).wrapping_add(0x1_u128))) { 0x1_u8 } else { 0x0_u8 });
        let v4013 = (v4012 >> 3) & 0x1_u8;
        let v4014 = (v4012 >> 2) & 0x1_u8;
        let v4015 = (v4012 >> 1) & 0x1_u8;
        let v4016 = v4012 & 0x1_u8;
        let mut end = *cpu;
        end.nzcv.n = v4013 == 1;
        end.nzcv.z = v4014 == 1;
        end.nzcv.c = v4015 == 1;
        end.nzcv.v = v4016 == 1;
        return Some(end);
    }
    None
}

/// CSEL_32_condsel
fn w1a820020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// CSEL_32_condsel
fn w1a823020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// CSEL_32_condsel
fn w1a82f020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = (v3968 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSEL_64_condsel
fn w9a820020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// CSEL_64_condsel
fn w9a823020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    None
}

/// CSEL_64_condsel
fn w9a82f020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = v3968;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSINC_32_condsel
fn w1a820420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = (v3969 as u32).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINC_32_condsel
fn w1a823420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = (v3969 as u32).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINC_32_condsel
fn w1a82f420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = (v3968 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSINC_64_condsel
fn w9a820420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = v3969.wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINC_64_condsel
fn w9a823420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = v3969.wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINC_64_condsel
fn w9a82f420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = v3968;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSINV_32_condsel
fn w5a820020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = (!(v3969 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINV_32_condsel
fn w5a823020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = (!(v3969 as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINV_32_condsel
fn w5a82f020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = (v3968 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSINV_64_condsel
fn wda820020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = !v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINV_64_condsel
fn wda823020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3972 = !v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3972);
        return Some(end);
    }
    None
}

/// CSINV_64_condsel
fn wda82f020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = v3968;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSNEG_32_condsel
fn w5a820420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3973 = (!(v3969 as u32)).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3973);
        return Some(end);
    }
    None
}

/// CSNEG_32_condsel
fn w5a823420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = (v3969 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3973 = (!(v3969 as u32)).wrapping_add(0x1_u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3973);
        return Some(end);
    }
    None
}

/// CSNEG_32_condsel
fn w5a82f420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = (v3968 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// CSNEG_64_condsel
fn wda820420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !v3959 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v566 = u8::from(cpu.nzcv.z);
        let v3959 = v566 == 0x1_u8;
        if !(!v3959) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3973 = (!v3969).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3973);
        return Some(end);
    }
    None
}

/// CSNEG_64_condsel
fn wda823420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !v3964 { break 'path; }
        let v3969 = x(cpu, 1);
        let v3971 = v3969;
        let mut end = *cpu;
        set(&mut end, 0, v3971);
        return Some(end);
    }
    'path: {
        let v569 = u8::from(cpu.nzcv.c);
        let v3964 = !(v569 == 0x1_u8);
        if !(!v3964) { break 'path; }
        let v3969 = x(cpu, 2);
        let v3973 = (!v3969).wrapping_add(0x1_u64);
        let mut end = *cpu;
        set(&mut end, 0, v3973);
        return Some(end);
    }
    None
}

/// CSNEG_64_condsel
fn wda82f420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3968 = x(cpu, 1);
        let v3970 = v3968;
        let mut end = *cpu;
        set(&mut end, 0, v3970);
        return Some(end);
    }
    None
}

/// ASRV_32_dp_2src
fn w1ac22820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = (v3952 as u32) as u128;
        let v3958 = x(cpu, 1);
        let v3961 = ((signed(((v3958 as u32) as u128), 32) >> (if ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) < 32 { ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) } else { 31 })) as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// ASRV_64_dp_2src
fn w9ac22820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = v3952 as u128;
        let v3958 = x(cpu, 1);
        let v3961 = (signed((v3958 as u128), 64) >> (if ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) < 64 { ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) } else { 63 })) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// LSLV_32_dp_2src
fn w1ac22020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = (v3952 as u32) as u128;
        let v3958 = x(cpu, 1);
        let v3961 = (if ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) < 32 { (v3958 as u32) << ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) } else { 0 }) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// LSLV_64_dp_2src
fn w9ac22020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = v3952 as u128;
        let v3958 = x(cpu, 1);
        let v3961 = if ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) < 64 { v3958 << ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) } else { 0 };
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// LSRV_32_dp_2src
fn w1ac22420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = (v3952 as u32) as u128;
        let v3958 = x(cpu, 1);
        let v3961 = (if ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) < 32 { (v3958 as u32) >> ((signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128) as u32) } else { 0 }) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// LSRV_64_dp_2src
fn w9ac22420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = v3952 as u128;
        let v3958 = x(cpu, 1);
        let v3961 = if ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) < 64 { v3958 >> ((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) } else { 0 };
        let mut end = *cpu;
        set(&mut end, 0, v3961);
        return Some(end);
    }
    None
}

/// RORV_32_dp_2src
fn w1ac22c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = (v3952 as u32) as u128;
        let v3957 = signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128;
        let v3958 = x(cpu, 1);
        if !(signed(v3957, 128) >= signed(0x0_u128, 128)) { break 'path; }
        let v3961 = v3957 == 0x0_u128;
        if !v3961 { break 'path; }
        let v3962 = (v3958 as u32) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3962);
        return Some(end);
    }
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = (v3952 as u32) as u128;
        let v3957 = signed((((if (signed((v3954 & 0x1f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x1f_u128).wrapping_sub(0x20_u128) } else { (v3954 & 0x1f_u128).wrapping_add(0x20_u128) }) } else { (v3954 & 0x1f_u128) }) as u64) as u128), 64) as u128;
        let v3958 = x(cpu, 1);
        let v3959 = v3958 as u32;
        if !(signed(v3957, 128) >= signed(0x0_u128, 128)) { break 'path; }
        let v3961 = v3957 == 0x0_u128;
        if !(!v3961) { break 'path; }
        let v3962 = if (signed(((signed(v3957, 128) % signed(0x20_u128, 128)) as u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x20_u128, 128) < signed(0x0_u128, 128)) { ((signed(v3957, 128) % signed(0x20_u128, 128)) as u128).wrapping_sub(0x20_u128) } else { ((signed(v3957, 128) % signed(0x20_u128, 128)) as u128).wrapping_add(0x20_u128) }) } else { ((signed(v3957, 128) % signed(0x20_u128, 128)) as u128) };
        let v3967 = ((if (v3962 as u32) < 32 { v3959 >> (v3962 as u32) } else { 0 }) | (if 0x20_u32.wrapping_sub((v3962 as u32)) < 32 { v3959 << 0x20_u32.wrapping_sub((v3962 as u32)) } else { 0 })) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// RORV_64_dp_2src
fn w9ac22c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = v3952 as u128;
        let v3957 = signed((((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) as u128), 64) as u128;
        let v3958 = x(cpu, 1);
        if !(signed(v3957, 128) >= signed(0x0_u128, 128)) { break 'path; }
        let v3961 = v3957 == 0x0_u128;
        if !v3961 { break 'path; }
        let v3962 = v3958;
        let mut end = *cpu;
        set(&mut end, 0, v3962);
        return Some(end);
    }
    'path: {
        let v3952 = x(cpu, 2);
        let v3954 = v3952 as u128;
        let v3957 = signed((((if (signed((v3954 & 0x3f_u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { (v3954 & 0x3f_u128).wrapping_sub(0x40_u128) } else { (v3954 & 0x3f_u128).wrapping_add(0x40_u128) }) } else { (v3954 & 0x3f_u128) }) as u64) as u128), 64) as u128;
        let v3958 = x(cpu, 1);
        let v3959 = v3958;
        if !(signed(v3957, 128) >= signed(0x0_u128, 128)) { break 'path; }
        let v3961 = v3957 == 0x0_u128;
        if !(!v3961) { break 'path; }
        let v3962 = if (signed(((signed(v3957, 128) % signed(0x40_u128, 128)) as u128), 128) < signed(0x0_u128, 128)) { (if (signed(0x40_u128, 128) < signed(0x0_u128, 128)) { ((signed(v3957, 128) % signed(0x40_u128, 128)) as u128).wrapping_sub(0x40_u128) } else { ((signed(v3957, 128) % signed(0x40_u128, 128)) as u128).wrapping_add(0x40_u128) }) } else { ((signed(v3957, 128) % signed(0x40_u128, 128)) as u128) };
        let v3967 = (if (v3962 as u64) < 64 { v3959 >> (v3962 as u64) } else { 0 }) | (if 0x40_u64.wrapping_sub((v3962 as u64)) < 64 { v3959 << 0x40_u64.wrapping_sub((v3962 as u64)) } else { 0 });
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// RBIT_32_dp_1src
fn w5ac00020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947 as u32;
        let v3949: u32 = kani::any();
        let v4078 = ((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((v3949 & 0x7fffffff_u32) | ((((v3948 as u8) & 0x1_u8) as u32) << 31)) & 0xbfffffff_u32) | (((((v3948 >> 1) as u8) & 0x1_u8) as u32) << 30)) & 0xdfffffff_u32) | (((((v3948 >> 2) as u8) & 0x1_u8) as u32) << 29)) & 0xefffffff_u32) | (((((v3948 >> 3) as u8) & 0x1_u8) as u32) << 28)) & 0xf7ffffff_u32) | (((((v3948 >> 4) as u8) & 0x1_u8) as u32) << 27)) & 0xfbffffff_u32) | (((((v3948 >> 5) as u8) & 0x1_u8) as u32) << 26)) & 0xfdffffff_u32) | (((((v3948 >> 6) as u8) & 0x1_u8) as u32) << 25)) & 0xfeffffff_u32) | (((((v3948 >> 7) as u8) & 0x1_u8) as u32) << 24)) & 0xff7fffff_u32) | (((((v3948 >> 8) as u8) & 0x1_u8) as u32) << 23)) & 0xffbfffff_u32) | (((((v3948 >> 9) as u8) & 0x1_u8) as u32) << 22)) & 0xffdfffff_u32) | (((((v3948 >> 10) as u8) & 0x1_u8) as u32) << 21)) & 0xffefffff_u32) | (((((v3948 >> 11) as u8) & 0x1_u8) as u32) << 20)) & 0xfff7ffff_u32) | (((((v3948 >> 12) as u8) & 0x1_u8) as u32) << 19)) & 0xfffbffff_u32) | (((((v3948 >> 13) as u8) & 0x1_u8) as u32) << 18)) & 0xfffdffff_u32) | (((((v3948 >> 14) as u8) & 0x1_u8) as u32) << 17)) & 0xfffeffff_u32) | (((((v3948 >> 15) as u8) & 0x1_u8) as u32) << 16)) & 0xffff7fff_u32) | (((((v3948 >> 16) as u8) & 0x1_u8) as u32) << 15)) & 0xffffbfff_u32) | (((((v3948 >> 17) as u8) & 0x1_u8) as u32) << 14)) & 0xffffdfff_u32) | (((((v3948 >> 18) as u8) & 0x1_u8) as u32) << 13)) & 0xffffefff_u32) | (((((v3948 >> 19) as u8) & 0x1_u8) as u32) << 12)) & 0xfffff7ff_u32) | (((((v3948 >> 20) as u8) & 0x1_u8) as u32) << 11)) & 0xfffffbff_u32) | (((((v3948 >> 21) as u8) & 0x1_u8) as u32) << 10)) & 0xfffffdff_u32) | (((((v3948 >> 22) as u8) & 0x1_u8) as u32) << 9)) & 0xfffffeff_u32) | (((((v3948 >> 23) as u8) & 0x1_u8) as u32) << 8)) & 0xffffff7f_u32) | (((((v3948 >> 24) as u8) & 0x1_u8) as u32) << 7)) & 0xffffffbf_u32) | (((((v3948 >> 25) as u8) & 0x1_u8) as u32) << 6)) & 0xffffffdf_u32) | (((((v3948 >> 26) as u8) & 0x1_u8) as u32) << 5)) & 0xffffffef_u32) | (((((v3948 >> 27) as u8) & 0x1_u8) as u32) << 4)) & 0xfffffff7_u32) | (((((v3948 >> 28) as u8) & 0x1_u8) as u32) << 3)) & 0xfffffffb_u32) | (((((v3948 >> 29) as u8) & 0x1_u8) as u32) << 2)) & 0xfffffffd_u32) | (((((v3948 >> 30) as u8) & 0x1_u8) as u32) << 1)) & 0xfffffffe_u32) | ((((v3948 >> 31) as u8) & 0x1_u8) as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v4078);
        return Some(end);
    }
    None
}

/// RBIT_64_dp_1src
fn wdac00020(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947;
        let v3949: u64 = kani::any();
        let v4206 = (((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((v3949 & 0x7fffffffffffffff_u64) | ((((v3948 as u8) & 0x1_u8) as u64) << 63)) & 0xbfffffffffffffff_u64) | (((((v3948 >> 1) as u8) & 0x1_u8) as u64) << 62)) & 0xdfffffffffffffff_u64) | (((((v3948 >> 2) as u8) & 0x1_u8) as u64) << 61)) & 0xefffffffffffffff_u64) | (((((v3948 >> 3) as u8) & 0x1_u8) as u64) << 60)) & 0xf7ffffffffffffff_u64) | (((((v3948 >> 4) as u8) & 0x1_u8) as u64) << 59)) & 0xfbffffffffffffff_u64) | (((((v3948 >> 5) as u8) & 0x1_u8) as u64) << 58)) & 0xfdffffffffffffff_u64) | (((((v3948 >> 6) as u8) & 0x1_u8) as u64) << 57)) & 0xfeffffffffffffff_u64) | (((((v3948 >> 7) as u8) & 0x1_u8) as u64) << 56)) & 0xff7fffffffffffff_u64) | (((((v3948 >> 8) as u8) & 0x1_u8) as u64) << 55)) & 0xffbfffffffffffff_u64) | (((((v3948 >> 9) as u8) & 0x1_u8) as u64) << 54)) & 0xffdfffffffffffff_u64) | (((((v3948 >> 10) as u8) & 0x1_u8) as u64) << 53)) & 0xffefffffffffffff_u64) | (((((v3948 >> 11) as u8) & 0x1_u8) as u64) << 52)) & 0xfff7ffffffffffff_u64) | (((((v3948 >> 12) as u8) & 0x1_u8) as u64) << 51)) & 0xfffbffffffffffff_u64) | (((((v3948 >> 13) as u8) & 0x1_u8) as u64) << 50)) & 0xfffdffffffffffff_u64) | (((((v3948 >> 14) as u8) & 0x1_u8) as u64) << 49)) & 0xfffeffffffffffff_u64) | (((((v3948 >> 15) as u8) & 0x1_u8) as u64) << 48)) & 0xffff7fffffffffff_u64) | (((((v3948 >> 16) as u8) & 0x1_u8) as u64) << 47)) & 0xffffbfffffffffff_u64) | (((((v3948 >> 17) as u8) & 0x1_u8) as u64) << 46)) & 0xffffdfffffffffff_u64) | (((((v3948 >> 18) as u8) & 0x1_u8) as u64) << 45)) & 0xffffefffffffffff_u64) | (((((v3948 >> 19) as u8) & 0x1_u8) as u64) << 44)) & 0xfffff7ffffffffff_u64) | (((((v3948 >> 20) as u8) & 0x1_u8) as u64) << 43)) & 0xfffffbffffffffff_u64) | (((((v3948 >> 21) as u8) & 0x1_u8) as u64) << 42)) & 0xfffffdffffffffff_u64) | (((((v3948 >> 22) as u8) & 0x1_u8) as u64) << 41)) & 0xfffffeffffffffff_u64) | (((((v3948 >> 23) as u8) & 0x1_u8) as u64) << 40)) & 0xffffff7fffffffff_u64) | (((((v3948 >> 24) as u8) & 0x1_u8) as u64) << 39)) & 0xffffffbfffffffff_u64) | (((((v3948 >> 25) as u8) & 0x1_u8) as u64) << 38)) & 0xffffffdfffffffff_u64) | (((((v3948 >> 26) as u8) & 0x1_u8) as u64) << 37)) & 0xffffffefffffffff_u64) | (((((v3948 >> 27) as u8) & 0x1_u8) as u64) << 36)) & 0xfffffff7ffffffff_u64) | (((((v3948 >> 28) as u8) & 0x1_u8) as u64) << 35)) & 0xfffffffbffffffff_u64) | (((((v3948 >> 29) as u8) & 0x1_u8) as u64) << 34)) & 0xfffffffdffffffff_u64) | (((((v3948 >> 30) as u8) & 0x1_u8) as u64) << 33)) & 0xfffffffeffffffff_u64) | (((((v3948 >> 31) as u8) & 0x1_u8) as u64) << 32)) & 0xffffffff7fffffff_u64) | (((((v3948 >> 32) as u8) & 0x1_u8) as u64) << 31)) & 0xffffffffbfffffff_u64) | (((((v3948 >> 33) as u8) & 0x1_u8) as u64) << 30)) & 0xffffffffdfffffff_u64) | (((((v3948 >> 34) as u8) & 0x1_u8) as u64) << 29)) & 0xffffffffefffffff_u64) | (((((v3948 >> 35) as u8) & 0x1_u8) as u64) << 28)) & 0xfffffffff7ffffff_u64) | (((((v3948 >> 36) as u8) & 0x1_u8) as u64) << 27)) & 0xfffffffffbffffff_u64) | (((((v3948 >> 37) as u8) & 0x1_u8) as u64) << 26)) & 0xfffffffffdffffff_u64) | (((((v3948 >> 38) as u8) & 0x1_u8) as u64) << 25)) & 0xfffffffffeffffff_u64) | (((((v3948 >> 39) as u8) & 0x1_u8) as u64) << 24)) & 0xffffffffff7fffff_u64) | (((((v3948 >> 40) as u8) & 0x1_u8) as u64) << 23)) & 0xffffffffffbfffff_u64) | (((((v3948 >> 41) as u8) & 0x1_u8) as u64) << 22)) & 0xffffffffffdfffff_u64) | (((((v3948 >> 42) as u8) & 0x1_u8) as u64) << 21)) & 0xffffffffffefffff_u64) | (((((v3948 >> 43) as u8) & 0x1_u8) as u64) << 20)) & 0xfffffffffff7ffff_u64) | (((((v3948 >> 44) as u8) & 0x1_u8) as u64) << 19)) & 0xfffffffffffbffff_u64) | (((((v3948 >> 45) as u8) & 0x1_u8) as u64) << 18)) & 0xfffffffffffdffff_u64) | (((((v3948 >> 46) as u8) & 0x1_u8) as u64) << 17)) & 0xfffffffffffeffff_u64) | (((((v3948 >> 47) as u8) & 0x1_u8) as u64) << 16)) & 0xffffffffffff7fff_u64) | (((((v3948 >> 48) as u8) & 0x1_u8) as u64) << 15)) & 0xffffffffffffbfff_u64) | (((((v3948 >> 49) as u8) & 0x1_u8) as u64) << 14)) & 0xffffffffffffdfff_u64) | (((((v3948 >> 50) as u8) & 0x1_u8) as u64) << 13)) & 0xffffffffffffefff_u64) | (((((v3948 >> 51) as u8) & 0x1_u8) as u64) << 12)) & 0xfffffffffffff7ff_u64) | (((((v3948 >> 52) as u8) & 0x1_u8) as u64) << 11)) & 0xfffffffffffffbff_u64) | (((((v3948 >> 53) as u8) & 0x1_u8) as u64) << 10)) & 0xfffffffffffffdff_u64) | (((((v3948 >> 54) as u8) & 0x1_u8) as u64) << 9)) & 0xfffffffffffffeff_u64) | (((((v3948 >> 55) as u8) & 0x1_u8) as u64) << 8)) & 0xffffffffffffff7f_u64) | (((((v3948 >> 56) as u8) & 0x1_u8) as u64) << 7)) & 0xffffffffffffffbf_u64) | (((((v3948 >> 57) as u8) & 0x1_u8) as u64) << 6)) & 0xffffffffffffffdf_u64) | (((((v3948 >> 58) as u8) & 0x1_u8) as u64) << 5)) & 0xffffffffffffffef_u64) | (((((v3948 >> 59) as u8) & 0x1_u8) as u64) << 4)) & 0xfffffffffffffff7_u64) | (((((v3948 >> 60) as u8) & 0x1_u8) as u64) << 3)) & 0xfffffffffffffffb_u64) | (((((v3948 >> 61) as u8) & 0x1_u8) as u64) << 2)) & 0xfffffffffffffffd_u64) | (((((v3948 >> 62) as u8) & 0x1_u8) as u64) << 1)) & 0xfffffffffffffffe_u64) | ((((v3948 >> 63) as u8) & 0x1_u8) as u64);
        let mut end = *cpu;
        set(&mut end, 0, v4206);
        return Some(end);
    }
    None
}

/// REV16_32_dp_1src
fn w5ac00420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947 as u32;
        let v3949: u32 = kani::any();
        let v3959 = ((((((((v3949 & 0xffff00ff_u32) | (((v3948 as u8) as u32) << 8)) & 0xffffff00_u32) | (((v3948 >> 8) as u8) as u32)) & 0xffffff_u32) | ((((v3948 >> 16) as u8) as u32) << 24)) & 0xff00ffff_u32) | ((((v3948 >> 24) as u8) as u32) << 16)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// REV16_64_dp_1src
fn wdac00420(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947;
        let v3949: u64 = kani::any();
        let v3967 = (((((((((((((((v3949 & 0xffffffffffff00ff_u64) | (((v3948 as u8) as u64) << 8)) & 0xffffffffffffff00_u64) | (((v3948 >> 8) as u8) as u64)) & 0xffffffff00ffffff_u64) | ((((v3948 >> 16) as u8) as u64) << 24)) & 0xffffffffff00ffff_u64) | ((((v3948 >> 24) as u8) as u64) << 16)) & 0xffff00ffffffffff_u64) | ((((v3948 >> 32) as u8) as u64) << 40)) & 0xffffff00ffffffff_u64) | ((((v3948 >> 40) as u8) as u64) << 32)) & 0xffffffffffffff_u64) | ((((v3948 >> 48) as u8) as u64) << 56)) & 0xff00ffffffffffff_u64) | ((((v3948 >> 56) as u8) as u64) << 48);
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// REV32_64_dp_1src
fn wdac00820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947;
        let v3949: u64 = kani::any();
        let v3967 = (((((((((((((((v3949 & 0xffffffff00ffffff_u64) | (((v3948 as u8) as u64) << 24)) & 0xffffffffff00ffff_u64) | ((((v3948 >> 8) as u8) as u64) << 16)) & 0xffffffffffff00ff_u64) | ((((v3948 >> 16) as u8) as u64) << 8)) & 0xffffffffffffff00_u64) | (((v3948 >> 24) as u8) as u64)) & 0xffffffffffffff_u64) | ((((v3948 >> 32) as u8) as u64) << 56)) & 0xff00ffffffffffff_u64) | ((((v3948 >> 40) as u8) as u64) << 48)) & 0xffff00ffffffffff_u64) | ((((v3948 >> 48) as u8) as u64) << 40)) & 0xffffff00ffffffff_u64) | ((((v3948 >> 56) as u8) as u64) << 32);
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// REV_32_dp_1src
fn w5ac00820(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947 as u32;
        let v3949: u32 = kani::any();
        let v3959 = ((((((((v3949 & 0xffffff_u32) | (((v3948 as u8) as u32) << 24)) & 0xff00ffff_u32) | ((((v3948 >> 8) as u8) as u32) << 16)) & 0xffff00ff_u32) | ((((v3948 >> 16) as u8) as u32) << 8)) & 0xffffff00_u32) | (((v3948 >> 24) as u8) as u32)) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3959);
        return Some(end);
    }
    None
}

/// REV_64_dp_1src
fn wdac00c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3948 = v3947;
        let v3949: u64 = kani::any();
        let v3967 = (((((((((((((((v3949 & 0xffffffffffffff_u64) | (((v3948 as u8) as u64) << 56)) & 0xff00ffffffffffff_u64) | ((((v3948 >> 8) as u8) as u64) << 48)) & 0xffff00ffffffffff_u64) | ((((v3948 >> 16) as u8) as u64) << 40)) & 0xffffff00ffffffff_u64) | ((((v3948 >> 24) as u8) as u64) << 32)) & 0xffffffff00ffffff_u64) | ((((v3948 >> 32) as u8) as u64) << 24)) & 0xffffffffff00ffff_u64) | ((((v3948 >> 40) as u8) as u64) << 16)) & 0xffffffffffff00ff_u64) | ((((v3948 >> 48) as u8) as u64) << 8)) & 0xffffffffffffff00_u64) | (((v3948 >> 56) as u8) as u64);
        let mut end = *cpu;
        set(&mut end, 0, v3967);
        return Some(end);
    }
    None
}

/// MADD_32A_dp_3src
fn w1b020c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = (v3951 as u32).wrapping_add((v3947 as u32).wrapping_mul((v3949 as u32))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// MADD_64A_dp_3src
fn w9b020c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = v3951.wrapping_add(v3947.wrapping_mul(v3949));
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// MSUB_32A_dp_3src
fn w1b028c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = (v3951 as u32).wrapping_sub((v3947 as u32).wrapping_mul((v3949 as u32))) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// MSUB_64A_dp_3src
fn w9b028c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = v3951.wrapping_sub(v3947.wrapping_mul(v3949));
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// UMADDL_64WA_dp_3src
fn w9ba20c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = v3951.wrapping_add((((v3947 as u32) as u128) as u64).wrapping_mul((((v3949 as u32) as u128) as u64)));
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// UMSUBL_64WA_dp_3src
fn w9ba28c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3951 = x(cpu, 3);
        let v3960 = v3951.wrapping_sub((((v3947 as u32) as u128) as u64).wrapping_mul((((v3949 as u32) as u128) as u64)));
        let mut end = *cpu;
        set(&mut end, 0, v3960);
        return Some(end);
    }
    None
}

/// UMULH_64_dp_3src
fn w9bc27c20(cpu: &Cpu) -> Option<Cpu> {
    'path: {
        let v3947 = x(cpu, 1);
        let v3949 = x(cpu, 2);
        let v3955 = ((v3947 as u128).wrapping_mul((v3949 as u128)) >> 64) as u64;
        let mut end = *cpu;
        set(&mut end, 0, v3955);
        return Some(end);
    }
    None
}

pub(super) fn sums(start: &Cpu) {
    agree(start, const { data(0x0b220020) }, w0b220020);
    agree(start, const { data(0x0b223020) }, w0b223020);
    agree(start, const { data(0x11000020) }, w11000020);
    agree(start, const { data(0x11333020) }, w11333020);
    agree(start, const { data(0x117ffc20) }, w117ffc20);
    agree(start, const { data(0x0b020020) }, w0b020020);
    agree(start, const { data(0x0b023020) }, w0b023020);
    agree(start, const { data(0x8b220020) }, w8b220020);
    agree(start, const { data(0x8b223020) }, w8b223020);
    agree(start, const { data(0x91000020) }, w91000020);
    agree(start, const { data(0x91333020) }, w91333020);
    agree(start, const { data(0x917ffc20) }, w917ffc20);
    agree(start, const { data(0x8b020020) }, w8b020020);
    agree(start, const { data(0x8b023020) }, w8b023020);
    agree(start, const { data(0x4b220020) }, w4b220020);
    agree(start, const { data(0x4b223020) }, w4b223020);
    agree(start, const { data(0x51000020) }, w51000020);
    agree(start, const { data(0x51333020) }, w51333020);
    agree(start, const { data(0x517ffc20) }, w517ffc20);
    agree(start, const { data(0x4b020020) }, w4b020020);
    agree(start, const { data(0x4b023020) }, w4b023020);
    agree(start, const { data(0xcb220020) }, wcb220020);
    agree(start, const { data(0xcb223020) }, wcb223020);
    agree(start, const { data(0xd1000020) }, wd1000020);
    agree(start, const { data(0xd1333020) }, wd1333020);
    agree(start, const { data(0xd17ffc20) }, wd17ffc20);
    agree(start, const { data(0xcb020020) }, wcb020020);
    agree(start, const { data(0xcb023020) }, wcb023020);
}

pub(super) fn sums_with_flags(start: &Cpu) {
    agree(start, const { data(0x2b220020) }, w2b220020);
    agree(start, const { data(0x2b223020) }, w2b223020);
    agree(start, const { data(0x31000020) }, w31000020);
    agree(start, const { data(0x31333020) }, w31333020);
    agree(start, const { data(0x317ffc20) }, w317ffc20);
    agree(start, const { data(0x2b020020) }, w2b020020);
    agree(start, const { data(0x2b023020) }, w2b023020);
    agree(start, const { data(0xab220020) }, wab220020);
    agree(start, const { data(0xab223020) }, wab223020);
    agree(start, const { data(0xb1000020) }, wb1000020);
    agree(start, const { data(0xb1333020) }, wb1333020);
    agree(start, const { data(0xb17ffc20) }, wb17ffc20);
    agree(start, const { data(0xab020020) }, wab020020);
    agree(start, const { data(0xab023020) }, wab023020);
    agree(start, const { data(0x6b220020) }, w6b220020);
    agree(start, const { data(0x6b223020) }, w6b223020);
    agree(start, const { data(0x71000020) }, w71000020);
    agree(start, const { data(0x71333020) }, w71333020);
    agree(start, const { data(0x717ffc20) }, w717ffc20);
    agree(start, const { data(0x6b020020) }, w6b020020);
    agree(start, const { data(0x6b023020) }, w6b023020);
    agree(start, const { data(0xeb220020) }, web220020);
    agree(start, const { data(0xeb223020) }, web223020);
    agree(start, const { data(0xf1000020) }, wf1000020);
    agree(start, const { data(0xf1333020) }, wf1333020);
    agree(start, const { data(0xf17ffc20) }, wf17ffc20);
    agree(start, const { data(0xeb020020) }, web020020);
    agree(start, const { data(0xeb023020) }, web023020);
}

pub(super) fn sums_with_carry(start: &Cpu) {
    agree(start, const { data(0x3a020020) }, w3a020020);
    agree(start, const { data(0xba020020) }, wba020020);
    agree(start, const { data(0x1a020020) }, w1a020020);
    agree(start, const { data(0x9a020020) }, w9a020020);
    agree(start, const { data(0x7a020020) }, w7a020020);
    agree(start, const { data(0xfa020020) }, wfa020020);
    agree(start, const { data(0x5a020020) }, w5a020020);
    agree(start, const { data(0xda020020) }, wda020020);
}

pub(super) fn logic(start: &Cpu) {
    agree(start, const { data(0x12000020) }, w12000020);
    agree(start, const { data(0x12333020) }, w12333020);
    agree(start, const { data(0x0a020020) }, w0a020020);
    agree(start, const { data(0x0a023020) }, w0a023020);
    agree(start, const { data(0x92000020) }, w92000020);
    agree(start, const { data(0x92333020) }, w92333020);
    agree(start, const { data(0x8a020020) }, w8a020020);
    agree(start, const { data(0x8a023020) }, w8a023020);
    agree(start, const { data(0x8ac2fc20) }, w8ac2fc20);
    agree(start, const { data(0x0a220020) }, w0a220020);
    agree(start, const { data(0x0a223020) }, w0a223020);
    agree(start, const { data(0x8a220020) }, w8a220020);
    agree(start, const { data(0x8a223020) }, w8a223020);
    agree(start, const { data(0x8ae2fc20) }, w8ae2fc20);
    agree(start, const { data(0x4a220020) }, w4a220020);
    agree(start, const { data(0x4a223020) }, w4a223020);
    agree(start, const { data(0xca220020) }, wca220020);
    agree(start, const { data(0xca223020) }, wca223020);
    agree(start, const { data(0xcae2fc20) }, wcae2fc20);
    agree(start, const { data(0x52000020) }, w52000020);
    agree(start, const { data(0x52333020) }, w52333020);
    agree(start, const { data(0x4a020020) }, w4a020020);
    agree(start, const { data(0x4a023020) }, w4a023020);
    agree(start, const { data(0xd2000020) }, wd2000020);
    agree(start, const { data(0xd2333020) }, wd2333020);
    agree(start, const { data(0xca020020) }, wca020020);
    agree(start, const { data(0xca023020) }, wca023020);
    agree(start, const { data(0xcac2fc20) }, wcac2fc20);
    agree(start, const { data(0x2a220020) }, w2a220020);
    agree(start, const { data(0x2a223020) }, w2a223020);
    agree(start, const { data(0xaa220020) }, waa220020);
    agree(start, const { data(0xaa223020) }, waa223020);
    agree(start, const { data(0xaae2fc20) }, waae2fc20);
    agree(start, const { data(0x32000020) }, w32000020);
    agree(start, const { data(0x32333020) }, w32333020);
    agree(start, const { data(0x2a020020) }, w2a020020);
    agree(start, const { data(0x2a023020) }, w2a023020);
    agree(start, const { data(0xb2000020) }, wb2000020);
    agree(start, const { data(0xb2333020) }, wb2333020);
    agree(start, const { data(0xaa020020) }, waa020020);
    agree(start, const { data(0xaa023020) }, waa023020);
    agree(start, const { data(0xaac2fc20) }, waac2fc20);
}

pub(super) fn logic_with_flags(start: &Cpu) {
    agree(start, const { data(0x72000020) }, w72000020);
    agree(start, const { data(0x72333020) }, w72333020);
    agree(start, const { data(0x6a020020) }, w6a020020);
    agree(start, const { data(0x6a023020) }, w6a023020);
    agree(start, const { data(0xf2000020) }, wf2000020);
    agree(start, const { data(0xf2333020) }, wf2333020);
    agree(start, const { data(0xea020020) }, wea020020);
    agree(start, const { data(0xea023020) }, wea023020);
    agree(start, const { data(0xeac2fc20) }, weac2fc20);
    agree(start, const { data(0x6a220020) }, w6a220020);
    agree(start, const { data(0x6a223020) }, w6a223020);
    agree(start, const { data(0xea220020) }, wea220020);
    agree(start, const { data(0xea223020) }, wea223020);
    agree(start, const { data(0xeae2fc20) }, weae2fc20);
}

pub(super) fn bitfields(start: &Cpu) {
    agree(start, const { data(0x33000020) }, w33000020);
    agree(start, const { data(0xb3400020) }, wb3400020);
    agree(start, const { data(0xb3733020) }, wb3733020);
    agree(start, const { data(0xb37ffc20) }, wb37ffc20);
    agree(start, const { data(0x13820020) }, w13820020);
    agree(start, const { data(0x13823020) }, w13823020);
    agree(start, const { data(0x13827c20) }, w13827c20);
    agree(start, const { data(0x93c20020) }, w93c20020);
    agree(start, const { data(0x93c23020) }, w93c23020);
    agree(start, const { data(0x93c2fc20) }, w93c2fc20);
    agree(start, const { data(0x13000020) }, w13000020);
    agree(start, const { data(0x93400020) }, w93400020);
    agree(start, const { data(0x93733020) }, w93733020);
    agree(start, const { data(0x937ffc20) }, w937ffc20);
    agree(start, const { data(0x53000020) }, w53000020);
    agree(start, const { data(0xd3400020) }, wd3400020);
    agree(start, const { data(0xd3733020) }, wd3733020);
    agree(start, const { data(0xd37ffc20) }, wd37ffc20);
}

pub(super) fn wide_moves(start: &Cpu) {
    agree(start, const { data(0x72800000) }, w72800000);
    agree(start, const { data(0x72b33320) }, w72b33320);
    agree(start, const { data(0x72bfffe0) }, w72bfffe0);
    agree(start, const { data(0xf2800000) }, wf2800000);
    agree(start, const { data(0xf2b33320) }, wf2b33320);
    agree(start, const { data(0xf2ffffe0) }, wf2ffffe0);
    agree(start, const { data(0x12800000) }, w12800000);
    agree(start, const { data(0x12b33320) }, w12b33320);
    agree(start, const { data(0x12bfffe0) }, w12bfffe0);
    agree(start, const { data(0x92800000) }, w92800000);
    agree(start, const { data(0x92b33320) }, w92b33320);
    agree(start, const { data(0x92ffffe0) }, w92ffffe0);
    agree(start, const { data(0x52800000) }, w52800000);
    agree(start, const { data(0x52b33320) }, w52b33320);
    agree(start, const { data(0x52bfffe0) }, w52bfffe0);
    agree(start, const { data(0xd2800000) }, wd2800000);
    agree(start, const { data(0xd2b33320) }, wd2b33320);
    agree(start, const { data(0xd2ffffe0) }, wd2ffffe0);
}

pub(super) fn conditional_compares(start: &Cpu) {
    agree(start, const { data(0x3a400820) }, w3a400820);
    agree(start, const { data(0x3a533823) }, w3a533823);
    agree(start, const { data(0x3a5ff82f) }, w3a5ff82f);
    agree(start, const { data(0x3a420020) }, w3a420020);
    agree(start, const { data(0x3a423023) }, w3a423023);
    agree(start, const { data(0x3a42f02f) }, w3a42f02f);
    agree(start, const { data(0xba400820) }, wba400820);
    agree(start, const { data(0xba533823) }, wba533823);
    agree(start, const { data(0xba5ff82f) }, wba5ff82f);
    agree(start, const { data(0xba420020) }, wba420020);
    agree(start, const { data(0xba423023) }, wba423023);
    agree(start, const { data(0xba42f02f) }, wba42f02f);
    agree(start, const { data(0x7a400820) }, w7a400820);
    agree(start, const { data(0x7a533823) }, w7a533823);
    agree(start, const { data(0x7a5ff82f) }, w7a5ff82f);
    agree(start, const { data(0x7a420020) }, w7a420020);
    agree(start, const { data(0x7a423023) }, w7a423023);
    agree(start, const { data(0x7a42f02f) }, w7a42f02f);
    agree(start, const { data(0xfa400820) }, wfa400820);
    agree(start, const { data(0xfa533823) }, wfa533823);
    agree(start, const { data(0xfa5ff82f) }, wfa5ff82f);
    agree(start, const { data(0xfa420020) }, wfa420020);
    agree(start, const { data(0xfa423023) }, wfa423023);
    agree(start, const { data(0xfa42f02f) }, wfa42f02f);
}

pub(super) fn conditional_selects(start: &Cpu) {
    agree(start, const { data(0x1a820020) }, w1a820020);
    agree(start, const { data(0x1a823020) }, w1a823020);
    agree(start, const { data(0x1a82f020) }, w1a82f020);
    agree(start, const { data(0x9a820020) }, w9a820020);
    agree(start, const { data(0x9a823020) }, w9a823020);
    agree(start, const { data(0x9a82f020) }, w9a82f020);
    agree(start, const { data(0x1a820420) }, w1a820420);
    agree(start, const { data(0x1a823420) }, w1a823420);
    agree(start, const { data(0x1a82f420) }, w1a82f420);
    agree(start, const { data(0x9a820420) }, w9a820420);
    agree(start, const { data(0x9a823420) }, w9a823420);
    agree(start, const { data(0x9a82f420) }, w9a82f420);
    agree(start, const { data(0x5a820020) }, w5a820020);
    agree(start, const { data(0x5a823020) }, w5a823020);
    agree(start, const { data(0x5a82f020) }, w5a82f020);
    agree(start, const { data(0xda820020) }, wda820020);
    agree(start, const { data(0xda823020) }, wda823020);
    agree(start, const { data(0xda82f020) }, wda82f020);
    agree(start, const { data(0x5a820420) }, w5a820420);
    agree(start, const { data(0x5a823420) }, w5a823420);
    agree(start, const { data(0x5a82f420) }, w5a82f420);
    agree(start, const { data(0xda820420) }, wda820420);
    agree(start, const { data(0xda823420) }, wda823420);
    agree(start, const { data(0xda82f420) }, wda82f420);
}

pub(super) fn variable_shifts(start: &Cpu) {
    agree(start, const { data(0x1ac22820) }, w1ac22820);
    agree(start, const { data(0x9ac22820) }, w9ac22820);
    agree(start, const { data(0x1ac22020) }, w1ac22020);
    agree(start, const { data(0x9ac22020) }, w9ac22020);
    agree(start, const { data(0x1ac22420) }, w1ac22420);
    agree(start, const { data(0x9ac22420) }, w9ac22420);
    agree(start, const { data(0x1ac22c20) }, w1ac22c20);
    agree(start, const { data(0x9ac22c20) }, w9ac22c20);
}

pub(super) fn reversals(start: &Cpu) {
    agree(start, const { data(0x5ac00020) }, w5ac00020);
    agree(start, const { data(0xdac00020) }, wdac00020);
    agree(start, const { data(0x5ac00420) }, w5ac00420);
    agree(start, const { data(0xdac00420) }, wdac00420);
    agree(start, const { data(0xdac00820) }, wdac00820);
    agree(start, const { data(0x5ac00820) }, w5ac00820);
    agree(start, const { data(0xdac00c20) }, wdac00c20);
}

pub(super) fn products(start: &Cpu) {
    agree(start, const { data(0x1b020c20) }, w1b020c20);
    agree(start, const { data(0x9b020c20) }, w9b020c20);
    agree(start, const { data(0x1b028c20) }, w1b028c20);
    agree(start, const { data(0x9b028c20) }, w9b028c20);
    agree(start, const { data(0x9ba20c20) }, w9ba20c20);
    agree(start, const { data(0x9ba28c20) }, w9ba28c20);
    agree(start, const { data(0x9bc27c20) }, w9bc27c20);
}

/// 命令の種類の形に合うが、公式のモデルが何もせずに拒む語。
pub(super) const UNASSIGNED: [u32; 38] = [
    0x0b22fc20,
    0x0bc2fc20,
    0x8b22fc20,
    0x8bc2fc20,
    0x4b22fc20,
    0x4bc2fc20,
    0xcb22fc20,
    0xcbc2fc20,
    0x2b22fc20,
    0x2bc2fc20,
    0xab22fc20,
    0xabc2fc20,
    0x6b22fc20,
    0x6bc2fc20,
    0xeb22fc20,
    0xebc2fc20,
    0x123ffc20,
    0x0ac2fc20,
    0x927ffc20,
    0x0ae2fc20,
    0x4ae2fc20,
    0x523ffc20,
    0x4ac2fc20,
    0xd27ffc20,
    0x2ae2fc20,
    0x323ffc20,
    0x2ac2fc20,
    0xb27ffc20,
    0x723ffc20,
    0x6ac2fc20,
    0xf27ffc20,
    0x6ae2fc20,
    0x33333020,
    0x333ffc20,
    0x13333020,
    0x133ffc20,
    0x53333020,
    0x533ffc20,
];
