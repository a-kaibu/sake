/*
 * 前の字で変わる単位 (guest/strkind.c の `r`: 長音・繰り返しの印) が、前の字ごとにどの単位と同じになるかを測る道具
 * (Windows 実機だけで走らせる)。
 *
 * 前の字 p (`BEFORE`) と印 m (`MARKS`) ごとに、列 `p v` から `p m` を `SEARCH` (StrStrIW か StrStrW) で探して見つかる v を、かなの全て・印の全て・
 * p 自身・ASCII の英数字から集める。同じ v の並びになる印をまとめて `<p> <m>,<m>,..=<v>,<v>,..` で書く (無ければ `=` の
 * 後ろは空)。
 *
 * 続けて `after`: 印の後ろに字が続いても同じか (`p m q` と `p v q`) が、違ったときだけ書く。
 */
#ifndef SAKE_GUEST_STRMARK_H
#define SAKE_GUEST_STRMARK_H

#include "out.h"

typedef unsigned short U;
IMPORT U *WINAPI SEARCH(const U *text, const U *wanted);

static const U MARKS[] = {0x2015, 0x3005, 0x3031, 0x3032, 0x3033, 0x3034, 0x3035, 0x303B, 0x309D, 0x309E, 0x30A0, 0x30FC, 0x30FD, 0x30FE, 0xA015, 0xFF70};
#define MARK_COUNT (sizeof MARKS / sizeof MARKS[0])
static U after[400];
static DWORD after_count;
static unsigned char hits[MARK_COUNT][400];
static DWORD different;

static void hex4(DWORD value) {
    char digits[5];
    int i;
    for (i = 0; i < 4; i++) {
        DWORD nibble = (value >> (12 - 4 * i)) & 0xFu;
        digits[i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[4] = 0;
    put(digits);
}

static void range(DWORD from, DWORD to) {
    DWORD i;
    for (i = from; i <= to; i++) {
        after[after_count] = (U)i;
        after_count++;
    }
}

static void before(U p) {
    BOOL done[MARK_COUNT];
    DWORD m;
    DWORD v;
    DWORD k;
    after[0] = p;
    for (m = 0; m < MARK_COUNT; m++) {
        U wanted[4];
        U text[4];
        done[m] = FALSE;
        wanted[0] = text[0] = p;
        wanted[1] = MARKS[m];
        for (v = 0; v < after_count; v++) {
            text[1] = after[v];
            wanted[2] = text[2] = 0;
            hits[m][v] = SEARCH(text, wanted) != NULL;
            wanted[2] = text[2] = 'b';
            wanted[3] = text[3] = 0;
            if ((SEARCH(text, wanted) != NULL) != (hits[m][v] != 0)) {
                different++;
            }
        }
    }
    for (m = 0; m < MARK_COUNT; m++) {
        BOOL first = TRUE;
        if (done[m]) {
            continue;
        }
        hex4(p);
        put(" ");
        for (k = m; k < MARK_COUNT; k++) {
            BOOL same = TRUE;
            for (v = 0; v < after_count; v++) {
                same = same && hits[k][v] == hits[m][v];
            }
            if (same) {
                if (k != m) {
                    put(",");
                }
                hex4(MARKS[k]);
                done[k] = TRUE;
            }
        }
        put("=");
        for (v = 0; v < after_count; v++) {
            if (hits[m][v] && (v == 0 || after[v] != p)) {
                if (!first) {
                    put(",");
                }
                first = FALSE;
                hex4(after[v]);
            }
        }
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    static const U OTHERS[] = {'a', 'A', 'z', '1', '-', ' ', 0xE9, 0x3B1, 0x410, 0xAC00, 0x4E00, 0x4E8C, 0x3001, 0x30FB, 0xFF21, 0xFF11, 0xD835};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    after_count = 1;
    range(0x3041, 0x3096);
    range(0x30A1, 0x30FA);
    range(0xFF66, 0xFF9D);
    for (i = 0; i < MARK_COUNT; i++) {
        range(MARKS[i], MARKS[i]);
    }
    range('0', '9');
    range('a', 'z');
    for (i = 0; i < sizeof OTHERS / sizeof OTHERS[0]; i++) {
        before(OTHERS[i]);
    }
    for (i = 0x3041; i <= 0x3096; i++) {
        before((U)i);
    }
    for (i = 0x30A1; i <= 0x30FA; i++) {
        before((U)i);
    }
    for (i = 0xFF66; i <= 0xFF9D; i++) {
        if (i != 0xFF70) {
            before((U)i);
        }
    }
    line("after different", different);
    ExitProcess(42);
}

#endif
