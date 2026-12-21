/*
 * NTFS の名前の照合 (大文字と小文字) のゲスト。対ごとに名前 A のファイルを作り、名前 B で開けるかを書く。
 * Windows は名前の各 UTF-16 単位を LCMAP_UPPERCASE と同じ表 (guest/casemap.golden) で大文字にして比べる:
 * Unicode の大文字小文字の畳み方とは違い、Kelvin 記号と k、Ohm 記号と ω、ẞ と ß、補助面の文字は別の名前になる。
 * 行: fold.<番号>=<1 なら同じ名前、0 と最後のエラーなら違う名前>
 * 終わりに作った名前 A のファイルを DeleteFileW で消す: delete.count=<消せた数>、delete.again=<もう一度消した答え> error=<最後のエラー>。
 * (根に名前を残すと、後で根を列挙する A 版のゲストが ANSI にできない名前に出会う。)
 */
#include "out.h"

typedef unsigned short WCHAR;
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE templ);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);

#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u
#define INVALID ((HANDLE)(~0u))

/* 対: A の文字列、B の文字列 (UTF-16、0 で終わる、最大 3 語)。 */
static const WCHAR pairs[][2][4] = {
    {{'k'}, {0x212A}},          /* 0 Kelvin */
    {{0x03C9}, {0x2126}},       /* 1 omega / Ohm */
    {{0x03C3}, {0x03C2}},       /* 2 sigma / final sigma */
    {{0x03A3}, {0x03C2}},       /* 3 Sigma / final sigma */
    {{'s'}, {0x017F}},          /* 4 long s */
    {{'i'}, {0x0131}},          /* 5 dotless i */
    {{'I'}, {0x0131}},          /* 6 */
    {{'i'}, {0x0130}},          /* 7 dotted I */
    {{0x00DF}, {0x1E9E}},       /* 8 sharp s / capital sharp s */
    {{0x00DF}, {'S', 'S'}},     /* 9 */
    {{0x00B5}, {0x03BC}},       /* 10 micro / mu */
    {{0x00B5}, {0x039C}},       /* 11 micro / Mu */
    {{0x03B8}, {0x03F4}},       /* 12 theta / capital theta symbol */
    {{0x00E9}, {0x00C9}},       /* 13 e acute (対照) */
    {{0xFF41}, {0xFF21}},       /* 14 fullwidth a (対照) */
    {{0x01C5}, {0x01C6}},       /* 15 Dz titlecase / dz */
    {{0x01C5}, {0x01C4}},       /* 16 Dz titlecase / DZ */
    {{0x24B6}, {0x24D0}},       /* 17 circled A / a */
    {{0x10D0}, {0x1C90}},       /* 18 Georgian an / Mtavruli */
    {{0x13A0}, {0xAB70}},       /* 19 Cherokee */
    {{0xD801, 0xDC00}, {0xD801, 0xDC28}}, /* 20 Deseret (補助面) */
    {{0x0430}, {0x0410}},       /* 21 Cyrillic a (対照) */
    {{0x2170}, {0x2160}},       /* 22 roman numeral (対照) */
    {{0x00FF}, {0x0178}},       /* 23 y diaeresis */
    {{0x0250}, {0x2C6F}},       /* 24 turned a (Unicode 5.1) */
    {{0x1E9B}, {0x1E60}},       /* 25 long s with dot / S dot */
    {{0x03B2}, {0x03D0}},       /* 26 beta / beta symbol */
    {{0x0399}, {0x0345}},       /* 27 Iota / ypogegrammeni */
    {{0x212B}, {0x00E5}},       /* 28 Angstrom / a ring */
    {{0x2C65}, {0x023A}},       /* 29 a stroke */
};

#define PAIRS (sizeof pairs / sizeof pairs[0])

/* 対 n の名前 (side 0 が A、1 が B): n、番号の 2 文字、_、対の文字列。 */
static void name_of(WCHAR *name, DWORD n, DWORD side) {
    DWORD i;
    name[0] = 'n';
    name[1] = (WCHAR)('a' + n / 26);
    name[2] = (WCHAR)('a' + n % 26);
    name[3] = '_';
    for (i = 0; i < 4; i++) {
        name[4 + i] = pairs[n][side][i];
    }
}

void entry(void) {
    DWORD n;
    DWORD deleted = 0;
    WCHAR first[12];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (n = 0; n < PAIRS; n++) {
        WCHAR a[12];
        WCHAR b[12];
        HANDLE h;
        name_of(a, n, 0);
        name_of(b, n, 1);
        h = CreateFileW(a, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
        put("fold.");
        put_hex(n);
        if (h == INVALID) {
            put("=create-failed ");
            put_hex(GetLastError());
            put("\r\n");
            continue;
        }
        CloseHandle(h);
        h = CreateFileW(b, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
        if (h == INVALID) {
            put("=0 ");
            put_hex(GetLastError());
            put("\r\n");
        } else {
            CloseHandle(h);
            put("=1\r\n");
        }
    }
    for (n = 0; n < PAIRS; n++) {
        WCHAR a[12];
        name_of(a, n, 0);
        if (DeleteFileW(a)) {
            deleted++;
        }
    }
    put("delete.count=");
    put_hex(deleted);
    put("\r\n");
    name_of(first, 0, 0);
    SetLastError(1234u);
    put("delete.again=");
    put_hex((DWORD)DeleteFileW(first));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    ExitProcess(42);
}
