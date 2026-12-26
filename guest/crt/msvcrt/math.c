/* ---- 数学の関数 (tan) -------------------------------------------------------------------- */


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

/* x87 の 80 ビットの値 (FSTP m80 の形)。この対象 (i686-pc-windows-msvc) の C の拡張精度の型は double と同じ 64 ビット
 * なので、80 ビットの途中の値は C の型では持てず、この形でメモリに置く。 */
typedef struct {
    unsigned int low;
    unsigned int high;
    unsigned short top;
} extended_bits;

/* 指数の欄がこれより小さい 80 ビットの値は、絶対値が double の最小の正規化数 2^-1022 より小さい。 */
#define EXTENDED_DOUBLE_NORMAL 0x3C01u

/* 80 ビットの値を double へ丸める。非正規化数の範囲 (絶対値が 2^-1022 より小さい) は 0 へ向けて切り捨て、他は最も近い値
 * (Windows 実機の msvcrt の ldexp と pow は非正規化数の結果を切り捨てる。floatlib.golden の ldexp.03.02・ldexp.26.07・
 * pow.r の 2 行目)。 */
static double narrow_chopping_denormals(const extended_bits *wide) {
    volatile double result;
    unsigned short saved, mode;
    __asm__ volatile("fnstcw %0" : "=m"(saved));
    mode = (wide->top & 0x7FFFu) < EXTENDED_DOUBLE_NORMAL ? (unsigned short)(saved | 0x0C00u) : saved;
    __asm__ volatile("fldcw %1\n\t"
                     "fldt %2\n\t"
                     "fstpl %0\n\t"
                     "fldcw %3"
                     : "=m"(result)
                     : "m"(mode), "m"(*wide), "m"(saved));
    return result;
}

/* x * 2^exp: FSCALE (80 ビットで正確) から double へ丸める (非正規化数の範囲は切り捨て)。あふれれば符号つきの
 * 無限大と errno を ERANGE、消えて 0 になっても errno は変えない。無限大はそのまま (errno は変えない)、NaN は静かに
 * して返し errno を EDOM (Windows 実機の floatlib.golden)。 */
double ldexp(double x, int exp) {
    unsigned int bits[2];
    unsigned int exponent;
    volatile double result;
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
    {
        extended_bits wide;
        __asm__ volatile("fildl %2\n\t"
                         "fldl %1\n\t"
                         "fscale\n\t"
                         "fstp %%st(1)\n\t"
                         "fstpt %0"
                         : "=m"(wide)
                         : "m"(x), "m"(exp));
        result = narrow_chopping_denormals(&wide);
    }
    double_bits(result, bits);
    if (((bits[1] >> 20) & 0x7FFu) == 0x7FFu) {
        set_errno(ERANGE);
    }
    return result;
}

/* x = 仮数 * 2^指数 (仮数の絶対値は [0.5, 1))。0 は 0 と指数 0。無限大と NaN は errno を EDOM にして NaN の
 * 不定値か静かにした NaN と、指数 -1 (Windows 実機の floatlib.golden)。 */
double frexp(double x, int *exp) {
    unsigned int bits[2];
    int exponent;
    double_bits(x, bits);
    exponent = (int)((bits[1] >> 20) & 0x7FFu);
    *exp = 0;
    if (exponent == 0x7FF) {
        *exp = -1;
        if ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0) {
            return nan_argument(bits);
        }
        set_errno(EDOM);
        return bits_double(0xFFF80000u, 0);
    }
    if (exponent == 0) {
        if ((bits[1] & 0xFFFFFu) == 0 && bits[0] == 0) {
            /* -0 も +0 を返す (Windows 実機の floatlib.golden の frexp.01)。 */
            return 0.0;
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

static int is_nan_bits(const unsigned int bits[2]) {
    return ((bits[1] >> 20) & 0x7FFu) == 0x7FFu && ((bits[1] & 0xFFFFFu) != 0 || bits[0] != 0);
}

static int is_infinite_bits(const unsigned int bits[2]) {
    return (bits[1] & 0x7FFFFFFFu) == 0x7FF00000u && bits[0] == 0;
}

/* x86 の呼び方の計算 (x87 のスタックで受け渡す _CIpow とその pow の規則)。 */
#ifdef _M_IX86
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

/* Windows 実機の msvcrt の pow の規則 (floatlib.golden):
 * - どちらかが NaN なら (y が 0 でも、x が 1 でも) 静かにした NaN (x が先) と EDOM。
 * - y が 0 なら 1。
 * - y が ±無限大: |x| が 1 なら、+無限大は 1、-無限大は NaN の不定値と EDOM。|x| < 1 (0 を含む) なら +無限大は 0、
 *   -無限大は +無限大。|x| > 1 (無限大を含む) なら +無限大は +無限大、-無限大は 0。errno は変えない。
 * - x が ±無限大: y > 0 なら無限大、y < 0 なら 0 (どちらも x が負で y が奇数の整数なら負)。errno は変えない。
 * - x が ±0: y < 0 なら無限大 (x が -0 で y が奇数の整数なら -無限大) と ERANGE。y > 0 なら 0 (奇数の整数なら x)。
 * - x が負で y が整数でなければ NaN の不定値と EDOM。
 * - |x| が 1 なら ±1。他は 80 ビットの中で 2^(y log2 |x|) を求めて double へ丸め、あふれれば無限大と ERANGE
 *   (消えて 0 になっても errno は変えない)。 */
static double power(double x, double y) {
    unsigned int xb[2], yb[2];
    int negate = 0;
    volatile double result;
    extended_bits wide;
    double magnitude;
    double_bits(x, xb);
    double_bits(y, yb);
    if (is_nan_bits(xb)) {
        return nan_argument(xb);
    }
    if (is_nan_bits(yb)) {
        return nan_argument(yb);
    }
    if (y == 0.0) {
        return 1.0;
    }
    magnitude = (xb[1] & 0x80000000u) ? -x : x;
    if (is_infinite_bits(yb)) {
        if (magnitude == 1.0) {
            if (y > 0.0) {
                return 1.0;
            }
            set_errno(EDOM);
            return bits_double(0xFFF80000u, 0);
        }
        if ((magnitude < 1.0) == (y > 0.0)) {
            return 0.0;
        }
        return bits_double(0x7FF00000u, 0);
    }
    if (is_infinite_bits(xb)) {
        int odd_negative = (xb[1] & 0x80000000u) && is_odd_integer(y);
        if (y > 0.0) {
            return odd_negative ? bits_double(0xFFF00000u, 0) : bits_double(0x7FF00000u, 0);
        }
        return odd_negative ? -0.0 : 0.0;
    }
    if (x == 0.0) {
        int odd = is_odd_integer(y);
        if (y < 0.0) {
            set_errno(ERANGE);
            return odd && (xb[1] & 0x80000000u) ? bits_double(0xFFF00000u, 0) : bits_double(0x7FF00000u, 0);
        }
        return odd ? x : 0.0;
    }
    if (xb[1] & 0x80000000u) {
        if (!is_integer(y)) {
            set_errno(EDOM);
            return bits_double(0xFFF80000u, 0);
        }
        negate = is_odd_integer(y);
    }
    if (magnitude == 1.0) {
        return negate ? -1.0 : 1.0;
    }
    /* 2^(y * log2|x|): 整数部を FSCALE、小数部を F2XM1 で。途中は呼び出し側の制御語の精度のまま求め (既定の 027f
     * では 53 ビットの仮数。64 ビットで求めると floatlib.golden の pow.12.06・pow.13.03 などが 1 ulp 違う)、double へは
     * 最後に一度だけ丸める (非正規化数の範囲は切り捨て)。 */
    __asm__ volatile("fldl %2\n\t"
                     "fldl %1\n\t"
                     "fyl2x\n\t"
                     "fld %%st(0)\n\t"
                     "frndint\n\t"
                     "fsubr %%st(0), %%st(1)\n\t"
                     "fxch %%st(1)\n\t"
                     "f2xm1\n\t"
                     "fld1\n\t"
                     "faddp\n\t"
                     "fscale\n\t"
                     "fstp %%st(1)\n\t"
                     "fstpt %0"
                     : "=m"(wide)
                     : "m"(magnitude), "m"(y));
    result = narrow_chopping_denormals(&wide);
    double_bits(result, xb);
    if (((xb[1] >> 20) & 0x7FFu) == 0x7FFu) {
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
#endif

/* ---- 逆三角関数と常用対数 (acos・asin・atan・log10) ----------------------------------------- */

/* 定義域の外の引数: NaN の不定値と EDOM。 */
static double domain_error(void) {
    set_errno(EDOM);
    return bits_double(0xFFF80000u, 0);
}

/* 絶対値が 1 を越える有限の値と無限大は定義域の外、NaN は静かにして EDOM。定義域の中なら 0 を返す。 */
static int outside_unit(double x, double *answer) {
    unsigned int bits[2];
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        *answer = nan_argument(bits);
        return 1;
    }
    if (x > 1.0 || x < -1.0) {
        *answer = domain_error();
        return 1;
    }
    return 0;
}

/* atan2(x, sqrt((1 + x)(1 - x)))。途中は x87 の中で求め、double へ一度だけ丸める。 */
double asin(double x) {
    volatile double result;
    double outside;
    if (outside_unit(x, &outside)) {
        return outside;
    }
    __asm__ volatile("fldl %1\n\t"
                     "fld1\n\t"
                     "faddl %1\n\t"
                     "fld1\n\t"
                     "fsubl %1\n\t"
                     "fmulp\n\t"
                     "fsqrt\n\t"
                     "fpatan\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(x));
    return result;
}

/* atan2(sqrt((1 + x)(1 - x)), x)。 */
double acos(double x) {
    volatile double result;
    double outside;
    if (outside_unit(x, &outside)) {
        return outside;
    }
    __asm__ volatile("fld1\n\t"
                     "faddl %1\n\t"
                     "fld1\n\t"
                     "fsubl %1\n\t"
                     "fmulp\n\t"
                     "fsqrt\n\t"
                     "fldl %1\n\t"
                     "fpatan\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(x));
    return result;
}

double atan(double x) {
    unsigned int bits[2];
    volatile double result;
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        return nan_argument(bits);
    }
    __asm__ volatile("fldl %1\n\t"
                     "fld1\n\t"
                     "fpatan\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(x));
    return result;
}

double log10(double x) {
    unsigned int bits[2];
    volatile double result;
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        return nan_argument(bits);
    }
    if (x == 0.0) {
        set_errno(ERANGE);
        return bits_double(0xFFF00000u, 0);
    }
    if (x < 0.0) {
        return domain_error();
    }
    __asm__ volatile("fldlg2\n\t"
                     "fldl %1\n\t"
                     "fyl2x\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(x));
    return result;
}

/* ---- 双曲線関数 (cosh・sinh・tanh) --------------------------------------------------------- */

/* ST(0) の t を取り除き、2^t - 1 を積む。n = rint(t)、u = 2^(t - n) - 1 として u * 2^n + (2^n - 1) (|t| <= 0.5 では
 * u そのもので、1 を足して引く桁落ちが無い)。 */
#define EXPM1_OF_ST0                                                                                                     \
    "fld %%st(0)\n\tfrndint\n\tfsubr %%st(0), %%st(1)\n\tfxch %%st(1)\n\tf2xm1\n\t"                                      \
    "fxch %%st(1)\n\tfld1\n\tfscale\n\tfstp %%st(1)\n\t"                                                                 \
    "fmul %%st(0), %%st(1)\n\tfld1\n\tfchs\n\tfaddp\n\tfaddp\n\t"

/* これより大きい |x| は e^-x が e^x の 80 ビットの末尾より小さい。 */
#define HYPERBOLIC_LARGE 40.0

/* これより大きい |x| は e^|x| / 2 が double の範囲を越える。指数がさらに大きいと 2^t の計算が 0 と無限大の積になる。 */
#define HYPERBOLIC_OVERFLOW 1000.0

/* 2^(|x| log2 e - 1) = e^|x| / 2 (途中の 80 ビットの値)。あふれは double へ丸める時に無限大になる。 */
static double half_exponential(double magnitude) {
    volatile double result;
    double one = 1.0;
    if (magnitude > HYPERBOLIC_OVERFLOW) {
        return bits_double(0x7FF00000u, 0);
    }
    __asm__ volatile("fldl2e\n\t"
                     "fmull %1\n\t"
                     "fsubl %2\n\t" EXPM1_OF_ST0
                     "fld1\n\t"
                     "faddp\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(magnitude), "m"(one));
    return result;
}

/* 制御語の精度を 64 ビットにして、途中の値を 80 ビットで持つ。前の制御語を返す。 */
static unsigned short extended_precision(void) {
    unsigned short saved, changed;
    __asm__ volatile("fnstcw %0" : "=m"(saved));
    changed = (unsigned short)(saved | 0x0300u);
    __asm__ volatile("fldcw %0" : : "m"(changed));
    return saved;
}

static void restore_precision(unsigned short saved) {
    __asm__ volatile("fldcw %0" : : "m"(saved));
}

/* 双曲線関数の NaN の引数は、静かにして、下の 32 ビットの下位 21 ビットをその語の 11 ビット右の値にして返し (上位
 * 11 ビットは残す)、errno を EDOM にする (Windows 実機の crthyp.golden)。 */
static double hyperbolic_nan(const unsigned int bits[2]) {
    set_errno(EDOM);
    return bits_double(bits[1] | 0x00080000u, (bits[0] & 0xFFE00000u) | (bits[0] >> 11));
}

/* 符号を付けて返し、有限の引数が無限大になれば ERANGE。 */
static double with_sign(double magnitude, int negative) {
    unsigned int bits[2];
    double_bits(magnitude, bits);
    if (((bits[1] >> 20) & 0x7FFu) == 0x7FFu) {
        set_errno(ERANGE);
    }
    return negative ? -magnitude : magnitude;
}

double sinh(double x) {
    unsigned int bits[2];
    unsigned short saved;
    volatile double result;
    double magnitude, half = 0.5;
    int negative;
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        return hyperbolic_nan(bits);
    }
    if (is_infinite_bits(bits) || x == 0.0) {
        return x;
    }
    negative = (bits[1] >> 31) != 0;
    magnitude = negative ? -x : x;
    saved = extended_precision();
    if (magnitude > HYPERBOLIC_LARGE) {
        result = half_exponential(magnitude);
    } else {
        /* e = e^|x| - 1 とすると sinh |x| = (e + e / (e + 1)) / 2。 */
        __asm__ volatile("fldl2e\n\t"
                         "fmull %1\n\t" EXPM1_OF_ST0
                         "fld %%st(0)\n\t"
                         "fld %%st(0)\n\t"
                         "fld1\n\t"
                         "faddp\n\t"
                         "fdivrp %%st, %%st(1)\n\t"
                         "faddp\n\t"
                         "fmull %2\n\t"
                         "fstpl %0"
                         : "=m"(result)
                         : "m"(magnitude), "m"(half));
    }
    restore_precision(saved);
    return with_sign(result, negative);
}

double cosh(double x) {
    unsigned int bits[2];
    unsigned short saved;
    volatile double result;
    double magnitude, half = 0.5;
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        return hyperbolic_nan(bits);
    }
    if (is_infinite_bits(bits)) {
        return bits_double(0x7FF00000u, 0);
    }
    magnitude = (bits[1] >> 31) != 0 ? -x : x;
    saved = extended_precision();
    if (magnitude > HYPERBOLIC_LARGE) {
        result = half_exponential(magnitude);
    } else {
        /* u = e^|x| とすると cosh x = (u + 1 / u) / 2。 */
        __asm__ volatile("fldl2e\n\t"
                         "fmull %1\n\t" EXPM1_OF_ST0
                         "fld1\n\t"
                         "faddp\n\t"
                         "fld %%st(0)\n\t"
                         "fld1\n\t"
                         "fdivp %%st, %%st(1)\n\t"
                         "faddp\n\t"
                         "fmull %2\n\t"
                         "fstpl %0"
                         : "=m"(result)
                         : "m"(magnitude), "m"(half));
    }
    restore_precision(saved);
    return with_sign(result, 0);
}

double tanh(double x) {
    unsigned int bits[2];
    unsigned short saved;
    volatile double result;
    double magnitude, twice;
    int negative;
    double_bits(x, bits);
    if (is_nan_bits(bits)) {
        return hyperbolic_nan(bits);
    }
    if (x == 0.0) {
        return x;
    }
    negative = (bits[1] >> 31) != 0;
    magnitude = negative ? -x : x;
    if (magnitude > HYPERBOLIC_LARGE) {
        return negative ? -1.0 : 1.0;
    }
    twice = magnitude + magnitude;
    saved = extended_precision();
    /* e = e^(2|x|) - 1 とすると tanh |x| = e / (e + 2)。 */
    __asm__ volatile("fldl2e\n\t"
                     "fmull %1\n\t" EXPM1_OF_ST0
                     "fld %%st(0)\n\t"
                     "fld1\n\t"
                     "faddp\n\t"
                     "fld1\n\t"
                     "faddp\n\t"
                     "fdivrp %%st, %%st(1)\n\t"
                     "fstpl %0"
                     : "=m"(result)
                     : "m"(twice));
    restore_precision(saved);
    return negative ? -result : result;
}
