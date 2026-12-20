/* ---- 数学の関数 (tan) -------------------------------------------------------------------- */

#define EDOM 33

/* msvcrt の tan と同じ: double の tan を double へ丸めて返す。x87 の FPTAN (80 ビットの途中の値) で求め、
 * double へ丸める。無限大は不定値 (負の静かな NaN)、NaN はそのまま静かにして返し、どちらも errno を EDOM にする (Windows 実機)。
 * |x| が 2^63 以上 (FPTAN の範囲の外) は、msvcrt の簡約を Windows で測っていないので止める。 */
double tan(double x) {
    unsigned int bits[2];
    unsigned int exponent;
    volatile double result;
    memcpy(bits, &x, sizeof(bits));
    exponent = (bits[1] >> 20) & 0x7FFu;
    if (exponent == 0x7FFu) {
        set_errno(EDOM);
        if ((bits[1] & 0xFFFFFu) == 0 && bits[0] == 0) {
            bits[1] = 0xFFF80000u;
            bits[0] = 0;
        } else {
            bits[1] |= 0x00080000u;
        }
        memcpy((void *)&result, bits, sizeof(bits));
        return result;
    }
    if (exponent >= 0x3FFu + 63u) {
        CrtUnsupported("tan", "絶対値が 2^63 以上の引数");
        return x;
    }
    /* FPTAN は tan を ST(1) に置いて 1 を積む。積んだ 1 を捨て、double へ丸めて書く。 */
    __asm__("fptan\n\tfstp %%st(0)" : "=t"(result) : "0"(x));
    return result;
}

/* ---- 丸めと指数 (floor・ceil・ldexp・frexp) と x87 で渡す関数 (_ftol・_CIpow) ------------------------- */

#define ERANGE 34

/* 浮動小数点数の除算の不具合 (初期の Pentium の FDIV) を回避するかの印。不具合の無い CPU では 0。 */
int _adjust_fdiv = 0;

static void double_bits(double x, unsigned int bits[2]) {
    memcpy(bits, &x, 8);
}

static double bits_double(unsigned int high, unsigned int low) {
    unsigned int bits[2];
    double value;
    bits[0] = low;
    bits[1] = high;
    memcpy(&value, bits, 8);
    return value;
}

/* NaN の引数: 静かにして返し、errno を EDOM にする (msvcrt の _handle_qnan1 と _handle_nans)。 */
static double nan_argument(unsigned int bits[2]) {
    set_errno(EDOM);
    return bits_double(bits[1] | 0x00080000u, bits[0]);
}

/* x87 の丸めの向きを `mode` (制御語の 10・11 ビット目) にして FRNDINT で整数にする。 */
static double round_with(double x, unsigned short mode) {
    unsigned short saved, changed;
    volatile double result;
    __asm__ volatile("fnstcw %0" : "=m"(saved));
    changed = (unsigned short)((saved & 0xF3FFu) | mode);
    __asm__ volatile("fldcw %1\n\tfrndint\n\tfldcw %2" : "=t"(result) : "m"(changed), "m"(saved), "0"(x));
    return result;
}

double floor(double x) {
    unsigned int bits[2];
    double_bits(x, bits);
    if (((bits[1] >> 20) & 0x7FFu) == 0x7FFu) {
        if ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0) {
            return nan_argument(bits);
        }
        return x;
    }
    return round_with(x, 0x0400u);
}

double ceil(double x) {
    unsigned int bits[2];
    double_bits(x, bits);
    if (((bits[1] >> 20) & 0x7FFu) == 0x7FFu) {
        if ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0) {
            return nan_argument(bits);
        }
        return x;
    }
    return round_with(x, 0x0800u);
}

/* x * 2^exp: FSCALE (80 ビットで正確) から double へ丸める。あふれれば符号つきの無限大、消えれば 0 で、
 * どちらも errno を ERANGE にする。NaN は静かにして返し errno を EDOM。 */
double ldexp(double x, int exp) {
    unsigned int bits[2];
    unsigned int exponent;
    volatile double result;
    double scale = (double)exp;
    double_bits(x, bits);
    exponent = (bits[1] >> 20) & 0x7FFu;
    if (exponent == 0x7FFu) {
        if ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0) {
            return nan_argument(bits);
        }
        return x;
    }
    if (exponent == 0 && (bits[1] & 0xFFFFFu) == 0 && bits[0] == 0) {
        return x;
    }
    __asm__("fscale\n\tfstp %%st(1)" : "=t"(result) : "0"(x), "u"(scale));
    double_bits(result, bits);
    exponent = (bits[1] >> 20) & 0x7FFu;
    if (exponent == 0x7FFu || (exponent == 0 && (bits[1] & 0xFFFFFu) == 0 && bits[0] == 0)) {
        set_errno(ERANGE);
    }
    return result;
}

/* x = 仮数 * 2^指数 (仮数の絶対値は [0.5, 1))。0 は 0 と指数 0。無限大と NaN は errno を EDOM にして NaN の
 * 不定値か静かにした NaN と、指数 0。 */
double frexp(double x, int *exp) {
    unsigned int bits[2];
    int exponent;
    double_bits(x, bits);
    exponent = (int)((bits[1] >> 20) & 0x7FFu);
    *exp = 0;
    if (exponent == 0x7FF) {
        if ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0) {
            return nan_argument(bits);
        }
        set_errno(EDOM);
        return bits_double(0xFFF80000u, 0);
    }
    if (exponent == 0) {
        if ((bits[1] & 0xFFFFFu) == 0 && bits[0] == 0) {
            return x;
        }
        /* 非正規化数は 2^54 を掛けて正規化してから数える。 */
        double_bits(x * 18014398509481984.0, bits);
        exponent = (int)((bits[1] >> 20) & 0x7FFu) - 54;
    }
    *exp = exponent - 1022;
    return bits_double((bits[1] & 0x800FFFFFu) | (1022u << 20), bits[0]);
}

/* _ftol: ST(0) を 0 へ向けて切り捨てた 64 ビットの整数を EDX:EAX に返し、ST(0) を取り除く。制御語は戻す。
 * 範囲の外と NaN は整数の不定値 (0x8000000000000000)。 */
__asm__(
    ".globl __ftol\n"
    "__ftol:\n"
    "\tsubl $12, %esp\n"
    "\tfnstcw 8(%esp)\n"
    "\tmovw 8(%esp), %ax\n"
    "\torw $0x0C00, %ax\n"
    "\tmovw %ax, 10(%esp)\n"
    "\tfldcw 10(%esp)\n"
    "\tfistpll (%esp)\n"
    "\tfldcw 8(%esp)\n"
    "\tmovl (%esp), %eax\n"
    "\tmovl 4(%esp), %edx\n"
    "\taddl $12, %esp\n"
    "\tret\n");

/* x の y 乗 (C の規則)。x87 の FYL2X と F2XM1・FSCALE で 80 ビットの中で求め、double へ丸める。 */
static int is_odd_integer(double y) {
    unsigned int bits[2];
    int exponent;
    double_bits(y, bits);
    exponent = (int)((bits[1] >> 20) & 0x7FFu) - 1023;
    if (exponent < 0 || exponent > 52) {
        return 0;
    }
    if (exponent == 0) {
        return (bits[1] & 0xFFFFFu) == 0 && bits[0] == 0;
    }
    if (exponent <= 20) {
        unsigned int below = 20 - exponent;
        unsigned int mask = (1u << below) - 1u;
        return bits[0] == 0 && (bits[1] & mask) == 0 && ((bits[1] >> below) & 1u) == 1u;
    }
    {
        unsigned int below = 52 - exponent;
        unsigned int mask = below == 0 ? 0 : (1u << below) - 1u;
        return (bits[0] & mask) == 0 && ((below == 32 ? bits[1] : bits[0] >> below) & 1u) == 1u;
    }
}

static int is_integer(double y) {
    return round_with(y, 0x0C00u) == y;
}

static double power(double x, double y) {
    unsigned int xb[2], yb[2];
    int negate = 0;
    volatile double result;
    double magnitude;
    double_bits(x, xb);
    double_bits(y, yb);
    if (y == 0.0) {
        return 1.0;
    }
    if (((xb[1] >> 20) & 0x7FFu) == 0x7FFu && ((xb[1] & 0xFFFFFu) != 0 || xb[0] != 0)) {
        return nan_argument(xb);
    }
    if (((yb[1] >> 20) & 0x7FFu) == 0x7FFu && ((yb[1] & 0xFFFFFu) != 0 || yb[0] != 0)) {
        return nan_argument(yb);
    }
    if (x == 0.0) {
        int odd = is_odd_integer(y);
        if (y < 0.0) {
            set_errno(ERANGE);
            return odd && (xb[1] & 0x80000000u) ? bits_double(0xFFF00000u, 0) : bits_double(0x7FF00000u, 0);
        }
        return odd ? x : 0.0;
    }
    if (x < 0.0) {
        if (!is_integer(y)) {
            set_errno(EDOM);
            return bits_double(0xFFF80000u, 0);
        }
        negate = is_odd_integer(y);
        magnitude = -x;
    } else {
        magnitude = x;
    }
    if (magnitude == 1.0) {
        return negate ? -1.0 : 1.0;
    }
    /* 2^(y * log2|x|): 整数部を FSCALE、小数部を F2XM1 で。 */
    __asm__("fyl2x\n\t"
            "fld %%st(0)\n\t"
            "frndint\n\t"
            "fsubr %%st(0), %%st(1)\n\t"
            "fxch %%st(1)\n\t"
            "f2xm1\n\t"
            "fld1\n\t"
            "faddp\n\t"
            "fscale\n\t"
            "fstp %%st(1)"
            : "=t"(result)
            : "0"(magnitude), "u"(y)
            : "st(1)");
    double_bits(result, xb);
    if (((xb[1] >> 20) & 0x7FFu) == 0x7FFu || (((xb[1] >> 20) & 0x7FFu) == 0 && (xb[1] & 0xFFFFFu) == 0 && xb[0] == 0)) {
        set_errno(ERANGE);
    }
    return negate ? -result : result;
}

double __cdecl pow_for_ci(double x, double y) {
    return power(x, y);
}

/* _CIpow: ST(1) を x、ST(0) を y として二つを取り除き、x の y 乗を ST(0) に積む。 */
__asm__(
    ".globl __CIpow\n"
    "__CIpow:\n"
    "\tsubl $16, %esp\n"
    "\tfstpl 8(%esp)\n"
    "\tfstpl (%esp)\n"
    "\tcall _pow_for_ci\n"
    "\taddl $16, %esp\n"
    "\tret\n");
