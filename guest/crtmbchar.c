#include "out.h"

/* msvcrt の多バイトの文字の分類と変換。値の範囲の全部で呼び、同じ答えが続く範囲をまとめて書く。 */

typedef unsigned char u8;
IMPORT int __cdecl _setmbcp(int page);
typedef int(__cdecl *Kind)(unsigned int);
#define KINDS(X)                                                                                                       \
    X(_ismbblead) X(_ismbbtrail) X(_ismbbkana) X(_ismbbkalnum) X(_ismbbkpunct) X(_ismbbkprint) X(_ismbbalpha)          \
    X(_ismbbalnum) X(_ismbbpunct) X(_ismbbgraph) X(_ismbbprint) X(_ismbcalpha) X(_ismbcupper) X(_ismbclower)           \
    X(_ismbcdigit) X(_ismbcspace) X(_ismbcalnum) X(_ismbcpunct) X(_ismbcgraph) X(_ismbcprint) X(_ismbchira)            \
    X(_ismbckata) X(_ismbcsymbol) X(_ismbclegal) X(_ismbcl0) X(_ismbcl1) X(_ismbcl2)
#define MAPS(X) X(_mbctolower) X(_mbctoupper) X(_mbctohira) X(_mbctokata) X(_mbcjistojms) X(_mbcjmstojis) X(_mbbtombc) X(_mbctombb)
#define DECLARE(name) IMPORT int __cdecl name(unsigned int c);
KINDS(DECLARE)
MAPS(DECLARE)
IMPORT int __cdecl _mbbtype(u8 c, int type);
IMPORT int __cdecl _mbsbtype(const u8 *s, SIZE_T at);
IMPORT int __cdecl _ismbslead(const u8 *start, const u8 *at);
IMPORT int __cdecl _ismbstrail(const u8 *start, const u8 *at);

/* 一バイトの全部と、二バイトの字の境目のある範囲。 */
static const unsigned int ranges[][2] = {
    {0, 0x17F}, {0x2120, 0x2180}, {0x7E20, 0x7F80}, {0x8100, 0x8500}, {0x8890, 0x88B0}, {0x9860, 0x98B0},
    {0xEA90, 0xEAB0}, {0xEFF0, 0xF060}, {0xFC40, 0xFC60},
};

static void hex(char *to, DWORD value) {
    int i;
    for (i = 0; i < 8; i++) {
        to[i] = "0123456789abcdef"[(value >> (28 - 4 * i)) & 15];
    }
}

static void run(unsigned int first, unsigned int last, DWORD answer) {
    char text[] = "  00000000-00000000:00000000\r\n";
    hex(text + 2, first);
    hex(text + 11, last);
    hex(text + 20, answer);
    put(text);
}

/* 答えが 0 でない範囲を書く。変換は答えと入力の差が同じ範囲をまとめる (差が 0 なら書かない)。 */
static void table(const char *name, Kind kind, int map) {
    int r;
    put(name);
    put("\r\n");
    for (r = 0; r < (int)(sizeof ranges / sizeof ranges[0]); r++) {
        unsigned int c;
        unsigned int first = ranges[r][0];
        DWORD kept = (DWORD)kind(first) - (map ? first : 0);
        for (c = first + 1; c <= ranges[r][1]; c++) {
            DWORD now = (DWORD)kind(c) - (map ? c : 0);
            if (now != kept) {
                if (kept != 0) {
                    run(first, c - 1, kept);
                }
                first = c;
                kept = now;
            }
        }
        if (kept != 0) {
            run(first, ranges[r][1], kept);
        }
    }
}

static void bytes(void) {
    static const u8 s[] = "a\x82\xa0\xb1\x82\x82\x01\x82\x20z\x82";
    unsigned int c;
    int type;
    int at;
    for (type = -1; type <= 2; type++) {
        DWORD kept = 0;
        unsigned int first = 0;
        line("mbbtype", (DWORD)type);
        for (c = 0; c <= 256; c++) {
            DWORD now = c < 256 ? (DWORD)_mbbtype((u8)c, type) : 0x100;
            if (c == 0) {
                kept = now;
            }
            if (now != kept) {
                run(first, c - 1, kept);
                first = c;
                kept = now;
            }
        }
    }
    for (at = 0; at < (int)sizeof s; at++) {
        line("sbtype", (DWORD)_mbsbtype(s, at));
        line("  slead", (DWORD)_ismbslead(s, s + at));
        line("  strail", (DWORD)_ismbstrail(s, s + at));
    }
}

void entry(void) {
    static const int pages[] = {932, 1252};
    int page;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (page = 0; page < 2; page++) {
        line("page", (DWORD)_setmbcp(pages[page]));
#define KIND_TABLE(name) table(#name, name, 0);
#define MAP_TABLE(name) table(#name, name, 1);
        KINDS(KIND_TABLE)
        MAPS(MAP_TABLE)
        bytes();
    }
    ExitProcess(42);
}
