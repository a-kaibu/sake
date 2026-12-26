/*
 * 双曲線関数の縦断シナリオ (msvcrt.dll の cosh・sinh・tanh): 境界の値、非正規化数、あふれ、無限大、NaN、擬似乱数の引数。値はビットの 16 進数で、errno と共に書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (実行ファイルの起動の部品が置くもの)。 */
int _fltused = 0;


IMPORT double cosh(double x);
IMPORT double sinh(double x);
IMPORT double tanh(double x);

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
    apply("cosh", cosh, high, low);
    apply("sinh", sinh, high, low);
    apply("tanh", tanh, high, low);
}

static const unsigned int values[][2] = {
    {0x00000000u, 0},          {0x80000000u, 0},          {0x00000000u, 0x12345u},     {0x80000000u, 1},
    {0x3C900000u, 1},          {0x3E400000u, 0},          {0x3FB99999u, 0x9999999Au},  {0x3FD62E42u, 0xFEFA39EFu},
    {0x3FE00000u, 0},          {0xBFE00000u, 0},          {0x3FF00000u, 0},            {0xBFF00000u, 0},
    {0x40000000u, 0},          {0x40240000u, 0},          {0x40360000u, 0},            {0x40440000u, 0},
    {0x40448000u, 0},          {0x40862E42u, 0xFEFA39EFu}, {0x408633CEu, 0x8FB9F87Eu}, {0x40863400u, 0},
    {0xC08634CCu, 0},          {0x408F4000u, 0},          {0x7FEFFFFFu, 0xFFFFFFFFu},  {0x7FF00000u, 0},
    {0xFFF00000u, 0},          {0x7FF80000u, 0},          {0x7FF00000u, 1},          {0x7FF80000u, 5},
    {0xFFF80000u, 0},          {0xFFF80000u, 7},          {0xFFF00000u, 1},          {0x7FF12345u, 0x6789u},
    {0x4202A05Fu, 0x20000000u}, {0x408F4800u, 0},         {0xFFEFFFFFu, 0xFFFFFFFFu}, {0x7FF80000u, 0x12345678u},
    {0x7FF80000u, 0xFFFFFFFFu}, {0x7FFFFFFFu, 0xFFFFFFFFu}, {0x7FF40000u, 0},         {0x7FF00000u, 0xFEDCBA98u},
    {0xFFF92345u, 0x00006789u}, {0x7FF80000u, 0x7FFu},    {0x7FF80000u, 0x800u},      {0x7FF00000u, 0x800u},
};

void entry(void) {
    unsigned int i;
    unsigned int seed = 12345;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(values) / sizeof(values[0]); i++) {
        show(values[i][0], values[i][1]);
    }
    /* 擬似乱数の引数 (指数は -30 から 30)。下の半分は 1 より小さくする。 */
    for (i = 0; i < 100; i++) {
        unsigned int high;
        unsigned int low;
        seed = seed * 1103515245u + 12345u;
        high = (seed >> 12) & 0xFFFFFu;
        seed = seed * 1103515245u + 12345u;
        low = seed;
        high |= (i < 50 ? 0x3FFu - 30u + (seed >> 26) % 30u : 0x3FFu - 4u + (seed >> 26) % 14u) << 20;
        if (seed & 0x10000u) {
            high |= 0x80000000u;
        }
        show(high, low);
    }
    fflush(stdout);
    ExitProcess(42);
}
