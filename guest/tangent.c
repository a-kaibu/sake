/*
 * 正接の縦断シナリオ (msvcrt.dll の tan): 0 と -0、小さい値と非正規化数、π/4 と π/2 の近く、負の値、
 * 簡約する大きさ (1e3 から 1e18)、無限大と NaN。値はビットの 16 進数で、errno と共に書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (実行ファイルの起動の部品が置くもの)。 */
int _fltused = 0;

IMPORT double tan(double x);

static void show(const char *name, unsigned int high, unsigned int low) {
    unsigned int bits[2];
    double value;
    double result;
    bits[0] = low;
    bits[1] = high;
    memcpy(&value, bits, sizeof(bits));
    *_errno() = 0;
    result = tan(value);
    memcpy(bits, &result, sizeof(bits));
    fprintf(stdout, "%s=%08x%08x errno=%d\n", name, bits[1], bits[0], *_errno());
}

void entry(void) {
    unsigned int i;
    unsigned int seed = 12345;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "tangent: start\n");
    show("zero", 0x00000000u, 0);
    show("minus_zero", 0x80000000u, 0);
    show("tiny", 0x3C900000u, 1);
    show("denormal", 0x00000000u, 0x12345);
    show("small", 0x3F50624Du, 0xD2F1A9FCu);
    show("half", 0x3FE00000u, 0);
    show("quarter_pi", 0x3FE921FBu, 0x54442D18u);
    show("one", 0x3FF00000u, 0);
    show("minus_one", 0xBFF00000u, 0);
    show("half_pi", 0x3FF921FBu, 0x54442D18u);
    show("half_pi_next", 0x3FF921FBu, 0x54442D19u);
    show("pi", 0x400921FBu, 0x54442D18u);
    show("ten", 0x40240000u, 0);
    show("thousand", 0x408F4000u, 0);
    show("million", 0x412E8480u, 0);
    show("e18", 0x43ABC16Du, 0x674EC800u);
    show("infinity", 0x7FF00000u, 0);
    show("minus_infinity", 0xFFF00000u, 0);
    show("nan", 0x7FF80000u, 0);
    show("signaling", 0x7FF00000u, 1);
    /* 擬似乱数の引数 (指数は -30 から 30)。 */
    for (i = 0; i < 40; i++) {
        unsigned int high;
        unsigned int low;
        seed = seed * 1103515245u + 12345u;
        high = (seed >> 12) & 0xFFFFFu;
        seed = seed * 1103515245u + 12345u;
        low = seed;
        high |= (0x3FFu - 30u + (seed >> 26) % 61u) << 20;
        if (seed & 0x10000u) {
            high |= 0x80000000u;
        }
        show("r", high, low);
    }
    fprintf(stdout, "tangent: done\n");
    fflush(stdout);
    ExitProcess(42);
}
