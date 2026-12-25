/*
 * 逆三角関数と常用対数の縦断シナリオ (msvcrt.dll の acos・asin・atan・log10): 境界の値、非正規化数、定義域の外、
 * 無限大、NaN、擬似乱数の引数。値はビットの 16 進数で、errno と共に書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (実行ファイルの起動の部品が置くもの)。 */
int _fltused = 0;

IMPORT double acos(double x);
IMPORT double asin(double x);
IMPORT double atan(double x);
IMPORT double log10(double x);

typedef double (*Function)(double);

static void apply(const char *name, Function function, unsigned int high, unsigned int low) {
    unsigned int bits[2];
    double value;
    double result;
    bits[0] = low;
    bits[1] = high;
    memcpy(&value, bits, sizeof(bits));
    *_errno() = 0;
    result = function(value);
    memcpy(bits, &result, sizeof(bits));
    fprintf(stdout, "%s %08x%08x=%08x%08x errno=%d\n", name, high, low, bits[1], bits[0], *_errno());
}

static void show(unsigned int high, unsigned int low) {
    apply("acos", acos, high, low);
    apply("asin", asin, high, low);
    apply("atan", atan, high, low);
    apply("log10", log10, high, low);
}

static const unsigned int values[][2] = {
    {0x00000000u, 0},          {0x80000000u, 0},           {0x00000000u, 0x12345u},     {0x80000000u, 1},
    {0x3C900000u, 1},          {0x3E400000u, 0},           {0x3FB99999u, 0x9999999Au},  {0x3FE00000u, 0},
    {0xBFE00000u, 0},          {0x3FE6A09Eu, 0x667F3BCDu}, {0x3FEFFFFFu, 0xFFFFFFFFu},  {0x3FF00000u, 0},
    {0xBFF00000u, 0},          {0x3FF00000u, 1},           {0xBFF00000u, 1},            {0x40000000u, 0},
    {0x40240000u, 0},          {0x40590000u, 0},           {0x3F847AE1u, 0x47AE147Bu},  {0x7FEFFFFFu, 0xFFFFFFFFu},
    {0x7FF00000u, 0},          {0xFFF00000u, 0},           {0x7FF80000u, 0},            {0x7FF00000u, 1},
};

void entry(void) {
    unsigned int i;
    unsigned int seed = 12345;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(values) / sizeof(values[0]); i++) {
        show(values[i][0], values[i][1]);
    }
    /* 擬似乱数の引数 (指数は -30 から 30)。下の半分は定義域の中に入れる。 */
    for (i = 0; i < 100; i++) {
        unsigned int high;
        unsigned int low;
        seed = seed * 1103515245u + 12345u;
        high = (seed >> 12) & 0xFFFFFu;
        seed = seed * 1103515245u + 12345u;
        low = seed;
        high |= (i < 50 ? 0x3FFu - 30u + (seed >> 26) % 30u : 0x3FFu - 8u + (seed >> 26) % 40u) << 20;
        if (seed & 0x10000u) {
            high |= 0x80000000u;
        }
        show(high, low);
    }
    fflush(stdout);
    ExitProcess(42);
}
