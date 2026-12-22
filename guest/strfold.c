/*
 * StrStrI・StrRStrI が同じとみなす字を、全ての字の組について測る道具 (Windows 実機だけで走らせる)。
 *
 * W: U+0001 から U+FFFF を並べた列から各単位を探し、StrStrIW の初めの場所が CharUpperW の同じ単位の中の最小、
 * StrRStrIW の終わりの場所が最大と合うかを見て、合わないものを書く。A: 実行のコードページの全ての字 (一バイトと、
 * IsDBCSLeadByte のバイトに 0x40 から 0xFC を続けた二バイト) を並べた列について、CharUpperBuffA で同じことを見る。
 */
#include "out.h"

IMPORT unsigned short *WINAPI StrStrIW(const unsigned short *text, const unsigned short *wanted);
IMPORT unsigned short *WINAPI StrRStrIW(const unsigned short *text, const unsigned short *last, const unsigned short *wanted);
IMPORT char *WINAPI StrStrIA(const char *text, const char *wanted);
IMPORT char *WINAPI StrRStrIA(const char *text, const char *last, const char *wanted);
IMPORT DWORD WINAPI CharUpperBuffW(unsigned short *text, DWORD count);
IMPORT DWORD WINAPI CharUpperBuffA(char *text, DWORD count);
IMPORT BOOL WINAPI IsDBCSLeadByte(unsigned char byte);

static unsigned short all_w[65536];
static unsigned short upper_w[65536];
static DWORD lowest[65536];
static DWORD highest[65536];
static char all_a[40000];
static DWORD start_a[70000];
static DWORD shown;
static DWORD different;

static void miss(const char *name, DWORD unit, DWORD got, DWORD want) {
    different++;
    if (shown < 400u) {
        shown++;
        put(name);
        put(" ");
        put_hex(unit);
        put(" got=");
        put_hex(got);
        put(" want=");
        put_hex(want);
        put("\r\n");
    }
}

static void ends(const char *name) {
    put(name);
    line(" different", different);
    different = 0;
    shown = 0;
}

static void group(DWORD key, DWORD value) {
    if (lowest[key] == 0xFFFFFFFFu) {
        lowest[key] = value;
    }
    highest[key] = value;
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < 65536u; i++) {
        lowest[i] = 0xFFFFFFFFu;
        highest[i] = 0;
    }
}

void entry(void) {
    DWORD i;
    DWORD n = 0;
    unsigned short one[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    clear();
    for (i = 1; i < 65536u; i++) {
        all_w[i - 1u] = (unsigned short)i;
        upper_w[i] = (unsigned short)i;
    }
    CharUpperBuffW(upper_w + 1, 65535u);
    for (i = 1; i < 65536u; i++) {
        group(upper_w[i], i);
    }
    one[1] = 0;
    for (i = 1; i < 65536u; i++) {
        unsigned short *place;
        one[0] = (unsigned short)i;
        place = StrStrIW(all_w, one);
        n = place == NULL ? 0 : (DWORD)(place - all_w) + 1u;
        if (n != lowest[upper_w[i]]) {
            miss("w first", i, n, lowest[upper_w[i]]);
        }
    }
    ends("w first");
    for (i = 1; i < 65536u; i++) {
        unsigned short *place;
        one[0] = (unsigned short)i;
        place = StrRStrIW(all_w, NULL, one);
        n = place == NULL ? 0 : (DWORD)(place - all_w) + 1u;
        if (n != highest[upper_w[i]]) {
            miss("w last", i, n, highest[upper_w[i]]);
        }
    }
    ends("w last");
    clear();
    n = 0;
    for (i = 1; i < 256u; i++) {
        if (!IsDBCSLeadByte((unsigned char)i)) {
            start_a[i] = n;
            all_a[n++] = (char)i;
        }
    }
    for (i = 0x100u; i < 65536u; i++) {
        if (IsDBCSLeadByte((unsigned char)(i >> 8)) && (i & 0xFFu) >= 0x40u && (i & 0xFFu) <= 0xFCu && (i & 0xFFu) != 0x7Fu) {
            start_a[i] = n;
            all_a[n++] = (char)(i >> 8);
            all_a[n++] = (char)i;
        }
    }
    line("a bytes", n);
    for (i = 1; i < 65536u; i++) {
        char up[3];
        DWORD key;
        BOOL wide = i > 0xFFu;
        if (start_a[i] == 0 && i != 1u) {
            continue;
        }
        up[0] = (char)(wide ? i >> 8 : i);
        up[1] = (char)(wide ? i : 0);
        CharUpperBuffA(up, wide ? 2u : 1u);
        key = wide ? ((DWORD)(unsigned char)up[0] << 8 | (unsigned char)up[1]) : (DWORD)(unsigned char)up[0];
        upper_w[i] = (unsigned short)key;
        group(key, start_a[i]);
    }
    for (i = 1; i < 65536u; i++) {
        char two[3];
        char *place;
        BOOL wide = i > 0xFFu;
        if (start_a[i] == 0 && i != 1u) {
            continue;
        }
        two[0] = (char)(wide ? i >> 8 : i);
        two[1] = (char)(wide ? i : 0);
        two[2] = 0;
        place = StrStrIA(all_a, two);
        n = place == NULL ? 0xFFFFFFFFu : (DWORD)(place - all_a);
        if (n != lowest[upper_w[i]]) {
            miss("a first", i, n, lowest[upper_w[i]]);
        }
        place = StrRStrIA(all_a, NULL, two);
        n = place == NULL ? 0xFFFFFFFFu : (DWORD)(place - all_a);
        if (n != highest[upper_w[i]]) {
            miss("a last", i, n, highest[upper_w[i]]);
        }
    }
    ends("a");
    ExitProcess(42);
}
