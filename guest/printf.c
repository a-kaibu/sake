/*
 * C のランタイムの書式つきの書き出しの縦断シナリオ (msvcrt.dll の fprintf・vfprintf):
 *
 * - 整数 (d i u o x X p) の印 (- + 空白 # 0)、幅と精度 (* と負の値を含む)、大きさ (h l I64 I32 ll L)。
 * - 精度があれば 0 の印を外し、値が 0 の # は 0x を付けない。精度 0 の値 0 は何も書かない。
 * - 文字と文字列 (NULL、精度で切る)、%n、%%、知らない変換の文字、返す文字の数。
 *
 * 全て stdout (文字の形、LF は CR LF になる) に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static int forward(const char *format, ...) {
    va_list args;
    int n;
    va_start(args, format);
    n = vfprintf(stdout, format, args);
    va_end(args);
    return n;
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
    fprintf(stdout, "c=[%c][%3c][%-3c]\n", 'a', 'b', 'c');
    fprintf(stdout, "s=[%s][%.2s][%5s][%-5s][%5.1s][%s]\n", "sake", "sake", "ab", "ab", "xyz", "");
    fprintf(stdout, "s.null=[%s][%.3s]\n", (char *)NULL, (char *)NULL);
    fprintf(stdout, "percent=[%%][%5%][%-5%]\n");
    fprintf(stdout, "unknown=[%y][%5y][%k]\n");
    fprintf(stdout, "n=[ab%ncd]", &count);
    fprintf(stdout, "=%d\n", count);
    fprintf(stdout, "hn=[abc%hn]", &small);
    fprintf(stdout, "=%d\n", (int)small);
    n = fprintf(stdout, "count=[%s%d]", "abc", 12345);
    fprintf(stdout, "=%d\n", n);
    n = forward("vfprintf=[%d|%s|%x]", 1, "two", 3u);
    fprintf(stdout, "=%d\n", n);
    n = fprintf(stdout, "lf=[\n]");
    fprintf(stdout, "=%d\n", n);
    fprintf(stdout, "ll=[%lld|%d]\n", 0x100000005LL, 7);
    fprintf(stdout, "printf: done\n");
    fflush(stdout);
    ExitProcess(42);
}
