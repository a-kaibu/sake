/*
 * C のランタイムの書式つきの書き出しの縦断シナリオ (msvcrt.dll の fprintf・vfprintf):
 *
 * - 整数 (d i u o x X p) の印 (- + 空白 # 0)、幅と精度 (* と負の値を含む)、大きさ (h l I64 I32 ll L)。
 * - 精度があれば 0 の印を外し、値が 0 の # は 0x を付けない。精度 0 の値 0 は何も書かない。
 * - 文字と文字列 (NULL、精度で切る)、%n (受け付けない)、%%、知らない変換の文字、返す文字の数。
 * - 浮動小数点数 (e E f g G): 丸め (0.5 の扱い、繰り上がり)、17 桁より先、指数の 3 桁、# と 0 の印、
 *   無限大と NaN (1.#INF・1.#IND・1.#QNAN・1.#SNAN を精度で丸めた形)、L。
 *
 * 全て stdout (文字の形、LF は CR LF になる) に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (実行ファイルの起動の部品が置くもの)。 */
int _fltused = 0;

static int forward(const char *format, ...) {
    va_list args;
    int n;
    va_start(args, format);
    n = vfprintf(stdout, format, args);
    va_end(args);
    return n;
}

static double from_bits(unsigned int high, unsigned int low) {
    double value;
    unsigned int bits[2];
    bits[0] = low;
    bits[1] = high;
    memcpy(&value, bits, sizeof(value));
    return value;
}

static void floats(void) {
    double inf = from_bits(0x7FF00000u, 0);
    double ind = from_bits(0xFFF80000u, 0);
    double qnan = from_bits(0x7FF80000u, 0);
    double snan = from_bits(0x7FF00000u, 1);
    double tiny = from_bits(0, 1);
    double big = from_bits(0x7FEFFFFFu, 0xFFFFFFFFu);
    fprintf(stdout, "f=[%f][%f][%f][%f][%f]\n", 0.0, 1.0, -2.5, 3.14159265358979, 1e10);
    fprintf(stdout, "f.neg_zero=[%f][%e][%g]\n", from_bits(0x80000000u, 0), from_bits(0x80000000u, 0),
            from_bits(0x80000000u, 0));
    fprintf(stdout, "f.prec=[%.0f][%.1f][%.2f][%.3f][%.10f]\n", 2.5, 0.25, 2.675, 1.0005, 1.0 / 3.0);
    fprintf(stdout, "f.half=[%.0f][%.0f][%.0f][%.0f][%.1f][%.1f]\n", 0.5, 1.5, 2.5, -0.5, 0.05, 0.15);
    fprintf(stdout, "f.small=[%.2f][%.2f][%.2f][%.2f][%f]\n", 0.0001, 0.005, 0.006, 0.0049999, 1e-7);
    fprintf(stdout, "f.long=[%.20f][%.30f]\n", 0.1, 1.0 / 3.0);
    fprintf(stdout, "f.int=[%.1f][%f]\n", 123456789012345678901234567890.0, 9007199254740993.0);
    fprintf(stdout, "f.carry=[%.1f][%.0f][%.2f]\n", 9.99, 9.5, 99.999);
    fprintf(stdout, "f.flags=[%8.2f][%-8.2f][%08.2f][%+.1f][% .1f][%#.0f][%+08.1f]\n", 3.14159, 3.14159, -3.14159,
            2.0, 2.0, 3.0, -1.5);
    fprintf(stdout, "e=[%e][%E][%e][%e][%.0e][%#.0e]\n", 0.0, 12345.678, -0.000123, 1e100, 5e-5, 5e-5);
    fprintf(stdout, "e.prec=[%.2e][%.10e][%.1e][%12.3e]\n", 9.996, 1.0 / 7.0, 9.96, 6.02e23);
    fprintf(stdout, "e.range=[%e][%e][%e][%e]\n", 1e308, 1e-308, big, tiny);
    fprintf(stdout, "g=[%g][%g][%g][%g][%g][%g][%g]\n", 0.0, 1.0, 100000.0, 1000000.0, 0.0001, 0.00001, 123.456);
    fprintf(stdout, "g.more=[%g][%G][%g][%g][%g][%g]\n", 1234567.0, 1e-10, 999999.5, 0.5, 1e15, -2.5e-5);
    fprintf(stdout, "g.prec=[%.0g][%.1g][%.2g][%.10g][%#g][%#.3g][%#.0g]\n", 123.0, 0.15, 0.0125, 1.0 / 3.0, 1.0, 2.0,
            5.0);
    fprintf(stdout, "g.width=[%10g][%-10g][%010g][%+g]\n", 1.5, 1.5, -1.5, 1.5);
    fprintf(stdout, "special=[%f][%f][%f][%f][%f]\n", inf, -inf, ind, qnan, snan);
    fprintf(stdout, "special.e=[%e][%E][%g][%G][%.2f][%.0f][%.1e][%10.3f]\n", inf, qnan, inf, ind, inf, inf, qnan,
            ind);
    fprintf(stdout, "L=[%Lf][%Le]\n", 1.25, 1.25);
}

/* 擬似乱数のビットの double (指数は全ての範囲、無限大と NaN を除く) を有効数字 17 桁で書く。同じ列を
 * crates/sake/tests/printf.rs が正確な展開から求めて比べる。 */
static void random_doubles(void) {
    unsigned int seed = 12345u;
    int i;
    for (i = 0; i < 64; i++) {
        unsigned int high;
        unsigned int low;
        seed = seed * 1103515245u + 12345u;
        high = seed;
        seed = seed * 1103515245u + 12345u;
        low = seed;
        if (((high >> 20) & 0x7FFu) == 0x7FFu) {
            high &= ~0x00100000u;
        }
        fprintf(stdout, "r=%.16e\n", from_bits(high, low));
    }
}

void entry(void) {
    int count = -1;
    short small = -1;
    int n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "printf: start\n");
    fprintf(stdout, "d=[%d][%d][%d][%i]\n", 0, 42, -42, 2147483647);
    fprintf(stdout, "d.min=[%d]\n", (int)0x80000000u);
    fprintf(stdout, "u=[%u][%u]\n", 0u, 4294967295u);
    fprintf(stdout, "x=[%x][%X][%#x][%#X][%#x]\n", 0xbeefu, 0xbeefu, 0xbeefu, 0xbeefu, 0u);
    fprintf(stdout, "o=[%o][%#o][%#o][%#.5o]\n", 8u, 8u, 0u, 8u);
    fprintf(stdout, "width=[%5d][%-5d][%05d][%-05d][%+5d][% 5d]\n", 42, 42, 42, 42, 42, 42);
    fprintf(stdout, "neg.width=[%5d][%-5d][%05d]\n", -42, -42, -42);
    fprintf(stdout, "sign=[%+d][%+d][% d][% d][%+ d][%+u]\n", 5, -5, 5, -5, 5, 5u);
    fprintf(stdout, "prec=[%.3d][%.0d][%.0d][%08.3d][%-8.3d][%.3x]\n", 7, 0, 1, 7, 7, 0xau);
    fprintf(stdout, "star=[%*d][%-*d][%*d][%.*d][%.*d]\n", 4, 1, 4, 2, -4, 3, 3, 4, -3, 5);
    fprintf(stdout, "hex.zero=[%#08x][%#-8x][%08X]\n", 0x1fu, 0x1fu, 0x1fu);
    fprintf(stdout, "short=[%hd][%hu][%hx]\n", 0x12345, 0xFFFF8000u, 0x12345);
    fprintf(stdout, "long=[%ld][%lu][%lx]\n", -7L, 7UL, 0xabcUL);
    fprintf(stdout, "i64=[%I64d][%I64u][%I64x][%I64X]\n", -1234567890123LL, 18446744073709551615ULL,
            0x123456789abcdefULL, 0xfedcba9876543210ULL);
    fprintf(stdout, "i64.min=[%I64d]\n", (long long)0x8000000000000000ULL);
    fprintf(stdout, "i32=[%I32d][%Id][%Ix]\n", -3, 4, 0xffu);
    fprintf(stdout, "L=[%Ld]\n", 9);
    fprintf(stdout, "p=[%p][%#p][%12p]\n", (void *)0x1234u, (void *)0xabcu, (void *)0x1u);
    if (printf("%c", 'c') != 1 || fprintf(stdout, "%c", '=') != 1 || forward("%c", '[') != 1) {
        ExitProcess(1);
    }
    printf("%c][%3c][%-3c]\n", 'a', 'b', 'c');
    fprintf(stdout, "s=[%s][%.2s][%5s][%-5s][%5.1s][%s]\n", "sake", "sake", "ab", "ab", "xyz", "");
    fprintf(stdout, "s.null=[%s][%.3s]\n", (char *)NULL, (char *)NULL);
    fprintf(stdout, "percent=[%%][%5%][%-5%]\n");
    fprintf(stdout, "unknown=[%y][%5y][%k]\n");
    *_errno() = 0;
    n = fprintf(stdout, "n=[ab%ncd]", &count);
    fprintf(stdout, "=%d|%d|%d\n", count, n, *_errno());
    fprintf(stdout, "hn=[abc%hn]", &small);
    fprintf(stdout, "=%d\n", (int)small);
    n = printf("count=[%s%d]", "abc", 12345);
    fprintf(stdout, "=%d\n", n);
    n = forward("vfprintf=[%d|%s|%x]", 1, "two", 3u);
    fprintf(stdout, "=%d\n", n);
    n = fprintf(stdout, "lf=[\n]");
    fprintf(stdout, "=%d\n", n);
    floats();
    random_doubles();
    fprintf(stdout, "ll=[%lld|%d]\n", 0x100000005LL, 7);
    fprintf(stdout, "printf: done\n");
    fflush(stdout);
    ExitProcess(42);
}
