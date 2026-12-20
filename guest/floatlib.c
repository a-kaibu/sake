/*
 * 浮動小数点数の小さな関数の縦断シナリオ (msvcrt.dll の floor・ceil・ldexp・frexp・_ftol・_CIpow・
 * _adjust_fdiv)。Ogg Vorbis の vorbis.dll (Bishop の体験版ほか) が読む。
 *
 * 値はビットの 16 進数で errno と共に書く。_ftol と _CIpow は x87 のスタックで渡す関数なので、アセンブリで
 * 呼び、呼んだ後の x87 の制御語とスタックの深さ (FSTSW の TOP) も書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

int _fltused = 0;

IMPORT double floor(double x);
IMPORT double ceil(double x);
IMPORT double ldexp(double x, int exp);
IMPORT double frexp(double x, int *exp);
IMPORT void _ftol(void);
IMPORT void _CIpow(void);
IMPORT int _adjust_fdiv;

static double from_bits(unsigned int high, unsigned int low) {
    unsigned int bits[2];
    double value;
    bits[0] = low;
    bits[1] = high;
    memcpy(&value, bits, sizeof(bits));
    return value;
}

static void put_double(const char *name, double value) {
    unsigned int bits[2];
    memcpy(bits, &value, sizeof(bits));
    fprintf(stdout, "%s=%08x%08x errno=%d\n", name, bits[1], bits[0], *_errno());
}

static const unsigned int samples[][2] = {
    {0x00000000u, 0}, {0x80000000u, 0}, {0x00000000u, 1}, {0x800FFFFFu, 0xFFFFFFFFu},
    {0x3FE00000u, 0}, {0xBFE00000u, 0}, {0x3FEFFFFFu, 0xFFFFFFFFu}, {0x3FF00000u, 0},
    {0x3FF80000u, 0}, {0xBFF80000u, 0}, {0x40040000u, 0}, {0xC0040000u, 0},
    {0x4330000Au, 0x00000001u}, {0x43300000u, 0x80000001u}, {0x43400000u, 0x00000001u}, {0xC3E00000u, 0},
    {0x43E00000u, 0}, {0x7FEFFFFFu, 0xFFFFFFFFu}, {0x7FF00000u, 0}, {0xFFF00000u, 0},
    {0x7FF80000u, 0}, {0xFFF80000u, 0}, {0x7FF00000u, 1}, {0x41DFFFFFu, 0xFFC00000u},
    {0xC1E00000u, 0}, {0x41E00000u, 0}, {0x3E112E0Bu, 0xE826D695u}, {0xC07F4000u, 0x00000001u},
};

#define SAMPLES (sizeof(samples) / sizeof(samples[0]))

static void rounding(void) {
    unsigned int i;
    for (i = 0; i < SAMPLES; i++) {
        double x = from_bits(samples[i][0], samples[i][1]);
        char name[32];
        sprintf(name, "floor.%02u", i);
        *_errno() = 0;
        put_double(name, floor(x));
        sprintf(name, "ceil.%02u", i);
        *_errno() = 0;
        put_double(name, ceil(x));
    }
}

static const int exponents[] = {0, 1, -1, 52, -52, 1023, 1024, -1022, -1074, -1075, 2098, -2098, 0x7FFFFFFF, (int)0x80000000u};

static void scaling(void) {
    unsigned int i, j;
    for (i = 0; i < SAMPLES; i++) {
        double x = from_bits(samples[i][0], samples[i][1]);
        int exp = 0x5A5A5A5A;
        char name[32];
        sprintf(name, "frexp.%02u", i);
        *_errno() = 0;
        put_double(name, frexp(x, &exp));
        fprintf(stdout, "frexp.%02u.exp=%d\n", i, exp);
        for (j = 0; j < sizeof(exponents) / sizeof(exponents[0]); j++) {
            sprintf(name, "ldexp.%02u.%02u", i, j);
            *_errno() = 0;
            put_double(name, ldexp(x, exponents[j]));
        }
    }
}

static unsigned short control(void) {
    unsigned short word;
    __asm__ volatile("fnstcw %0" : "=m"(word));
    return word;
}

static unsigned short status(void) {
    unsigned short word;
    __asm__ volatile("fnstsw %0" : "=m"(word));
    return word;
}

static void set_control(unsigned short word) {
    __asm__ volatile("fldcw %0" : : "m"(word));
}

static void truncating(void) {
    static const unsigned short modes[] = {0x027F, 0x067F, 0x0A7F, 0x0E7F, 0x007F};
    unsigned int i, m;
    for (m = 0; m < sizeof(modes) / sizeof(modes[0]); m++) {
        for (i = 0; i < SAMPLES; i++) {
            double x = from_bits(samples[i][0], samples[i][1]);
            unsigned int low, high;
            unsigned short after, top;
            set_control(modes[m]);
            __asm__ volatile("fnclex\n\tfldl %2\n\tcall *%3" : "=a"(low), "=d"(high) : "m"(x), "r"(_ftol) : "ecx", "memory", "cc");
            after = control();
            top = (unsigned short)((status() >> 11) & 7u);
            fprintf(stdout, "ftol.%04x.%02u=%08x%08x cw=%04x top=%u\n", modes[m], i, high, low, after, top);
        }
    }
    set_control(0x027F);
}

static const unsigned int bases[][2] = {
    {0x00000000u, 0}, {0x80000000u, 0}, {0x3FF00000u, 0}, {0xBFF00000u, 0}, {0x40000000u, 0}, {0xC0000000u, 0},
    {0x3FE00000u, 0}, {0x400921FBu, 0x54442D18u}, {0x7FF00000u, 0}, {0xFFF00000u, 0}, {0x7FF80000u, 0}, {0x00000000u, 1},
    {0x40240000u, 0}, {0x3FEFFFFFu, 0xFFFFFFFFu}, {0x3FF00000u, 1},
};

static const unsigned int powers[][2] = {
    {0x00000000u, 0}, {0x80000000u, 0}, {0x3FF00000u, 0}, {0xBFF00000u, 0}, {0x40000000u, 0}, {0xC0000000u, 0},
    {0x3FE00000u, 0}, {0x40080000u, 0}, {0xC0080000u, 0}, {0x7FF00000u, 0}, {0xFFF00000u, 0}, {0x7FF80000u, 0},
    {0x408F4000u, 0}, {0xC08F4000u, 0}, {0x43E00000u, 0}, {0x3FD55555u, 0x55555555u}, {0x40A00000u, 0x00000001u},
};

static double call_pow(double x, double y, unsigned short *after, unsigned short *top) {
    double result;
    __asm__ volatile("fnclex\n\tfldl %1\n\tfldl %2\n\tcall *%3\n\tfstpl %0" : "=m"(result) : "m"(x), "m"(y), "r"(_CIpow) : "eax", "ecx", "edx", "memory", "cc");
    *after = control();
    *top = (unsigned short)((status() >> 11) & 7u);
    return result;
}

static void powering(void) {
    unsigned int i, j, seed = 2468;
    for (i = 0; i < sizeof(bases) / sizeof(bases[0]); i++) {
        for (j = 0; j < sizeof(powers) / sizeof(powers[0]); j++) {
            unsigned short after, top;
            double result;
            char name[32];
            *_errno() = 0;
            result = call_pow(from_bits(bases[i][0], bases[i][1]), from_bits(powers[j][0], powers[j][1]), &after, &top);
            sprintf(name, "pow.%02u.%02u", i, j);
            put_double(name, result);
            fprintf(stdout, "pow.%02u.%02u.cw=%04x top=%u\n", i, j, after, top);
        }
    }
    /* 擬似乱数の底 (正、指数は -20 から 20) と冪 (指数は -8 から 8、符号は両方)。 */
    for (i = 0; i < 60; i++) {
        unsigned int xh, xl, yh, yl;
        unsigned short after, top;
        double result;
        seed = seed * 1103515245u + 12345u;
        xh = (seed >> 12) & 0xFFFFFu;
        seed = seed * 1103515245u + 12345u;
        xl = seed;
        xh |= (0x3FFu - 20u + (seed >> 26) % 41u) << 20;
        seed = seed * 1103515245u + 12345u;
        yh = (seed >> 12) & 0xFFFFFu;
        seed = seed * 1103515245u + 12345u;
        yl = seed;
        yh |= (0x3FFu - 8u + (seed >> 26) % 17u) << 20;
        if (seed & 0x10000u) {
            yh |= 0x80000000u;
        }
        *_errno() = 0;
        result = call_pow(from_bits(xh, xl), from_bits(yh, yl), &after, &top);
        put_double("pow.r", result);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "floatlib: start\n");
    fprintf(stdout, "adjust_fdiv=%d\n", _adjust_fdiv);
    fprintf(stdout, "initial.cw=%04x\n", control());
    rounding();
    scaling();
    truncating();
    powering();
    fprintf(stdout, "floatlib: done\n");
    fflush(stdout);
    ExitProcess(42);
}
