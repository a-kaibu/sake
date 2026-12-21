/*
 * shlwapi のパスの関数の格子 (guest/pathgrid.c は A、guest/pathgridw.c は W)。`PG_WIDE` を 0 か 1 にしてから読む。
 *
 * 6 つの字 (`a` `\` `/` `:` `.` と、A では 0x83 (932 の先頭のバイト)、W では U+30BD) を長さ 0 から 4 まで並べた全ての
 * 文字列 (1555 個) と、手で選んだ長い文字列 (`EXTRA`) について、一つの文字列ごとに一行 `p<番号>=<文字列> <関数>:<結果> ...`
 * を書く。各関数は 'x' で埋めた 300 単位のバッファへ写した文字列に呼び、返り値 (ポインタは初めからの単位の数、NULL は N)
 * と、書き換えたバッファ (変わらなければ `=`、変われば文字列の長さ + 2 単位まで) を書く。各呼び出しの前に最後のエラーを
 * 1234 にし、変わっていれば `!<16 進>` を足す。
 *
 * 字の書き方: 0x21-0x7e は (`_` `~` `%` を除き) そのまま、空白は `_`、0 は `~`、A の 0x83 と W の U+30BD は `L`、他は
 * `%<16 進>`。
 */
#ifndef SAKE_GUEST_PATHGRID_H
#define SAKE_GUEST_PATHGRID_H

#include "out.h"

#if PG_WIDE
typedef unsigned short TCH;
#define PG(name) name##W
#define LEAD 0x30BDu
#else
typedef unsigned char TCH;
#define PG(name) name##A
#define LEAD 0x83u
#endif

typedef TCH *PTCH;

IMPORT BOOL WINAPI PG(PathRemoveFileSpec)(PTCH path);
IMPORT PTCH WINAPI PG(PathFindFileName)(const TCH *path);
IMPORT PTCH WINAPI PG(PathFindExtension)(const TCH *path);
IMPORT PTCH WINAPI PG(PathRemoveBackslash)(PTCH path);
IMPORT PTCH WINAPI PG(PathAddBackslash)(PTCH path);
IMPORT void WINAPI PG(PathStripPath)(PTCH path);
IMPORT BOOL WINAPI PG(PathIsRelative)(const TCH *path);
IMPORT BOOL WINAPI PG(PathIsUNC)(const TCH *path);
IMPORT BOOL WINAPI PG(PathIsRoot)(const TCH *path);
IMPORT BOOL WINAPI PG(PathStripToRoot)(PTCH path);
IMPORT PTCH WINAPI PG(PathSkipRoot)(const TCH *path);
IMPORT PTCH WINAPI PG(PathFindNextComponent)(const TCH *path);
IMPORT int WINAPI PG(PathGetDriveNumber)(const TCH *path);
IMPORT void WINAPI PG(PathRemoveExtension)(PTCH path);
IMPORT BOOL WINAPI PG(PathUnquoteSpaces)(PTCH path);
IMPORT void WINAPI PG(PathRemoveBlanks)(PTCH path);
IMPORT BOOL WINAPI PG(PathIsFileSpec)(const TCH *path);
IMPORT void WINAPI PG(PathRemoveArgs)(PTCH path);
IMPORT PTCH WINAPI PG(PathGetArgs)(const TCH *path);
IMPORT BOOL WINAPI PG(PathIsUNCServer)(const TCH *path);
IMPORT BOOL WINAPI PG(PathIsUNCServerShare)(const TCH *path);
IMPORT BOOL WINAPI PG(PathQuoteSpaces)(PTCH path);
IMPORT BOOL WINAPI PG(PathAddExtension)(PTCH path, const TCH *ext);
IMPORT BOOL WINAPI PG(PathRenameExtension)(PTCH path, const TCH *ext);

#define MARK 1234u
#define SIZE 300u
#define FILL 0x78u
#define SYMBOLS 6u
#define LONGEST 4u

static const TCH ALPHABET[SYMBOLS] = {'a', '\\', '/', ':', '.', LEAD};
static const TCH DOT_T[3] = {'.', 't', 0};

/* 手で選んだ文字列 (A では 0x83 0x5C が 932 のソ。W では L を U+30BD にする)。ASCII だけで書く。 */
static const char *const EXTRA[] = {
    "C:\\dir\\file.txt",
    "C:\\dir\\file.txt\\",
    "C:\\dir\\",
    "C:\\file",
    "C:file.txt",
    "\\\\server\\share\\dir\\file",
    "\\\\server\\share\\",
    "\\\\server\\share",
    "\\\\server\\",
    "\\\\server",
    "\\\\?\\C:\\dir\\file",
    "\\\\?\\C:\\",
    "\\\\?\\C:",
    "\\\\?\\UNC\\server\\share\\file",
    "\\\\?\\UNC\\server\\share",
    "\\\\?\\Volume{1}\\dir",
    "\\\\.\\C:\\dir",
    "dir\\file.tar.gz",
    "dir.d\\file",
    "a b.c d",
    "file. txt",
    "file .txt",
    "  lead and trail  ",
    "\"quoted path\"",
    "\"quoted\" path",
    "\"",
    "\"\"",
    "\"a",
    "a\"",
    "prog.exe arg1 arg2",
    "\"C:\\Program Files\\x.exe\" -a -b",
    "C:\\Program Files\\x.exe",
    "nospace",
    "with space",
    "C:\\L\\\\La\\L\\",
    "L\\",
    "C:\\aL",
    "C:\\L.L\\L",
    "a\\L\\",
    "...",
    "..\\..",
    ".\\a",
    "C:\\a/b",
    "C:/a\\b",
    "a::b",
    "Z:",
    "z:\\",
    "1:\\",
    "@:\\",
    "C:\\dir\\long.extension",
    "C:\\dir\\file.",
    "C:\\dir\\.hidden",
};
#define EXTRAS (sizeof EXTRA / sizeof EXTRA[0])

static TCH text[SIZE];
static TCH buf[SIZE];
static DWORD text_len;

static void put_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    put(digits + at);
}

static void put_int(int value) {
    if (value < 0) {
        put("-");
        put_dec((DWORD)(-value));
    } else {
        put_dec((DWORD)value);
    }
}

static void put_unit(DWORD unit) {
    char one[2];
    one[1] = 0;
    if (unit == 0) {
        put("~");
    } else if (unit == ' ') {
        put("_");
    } else if (unit == LEAD) {
        put("L");
    } else if (unit >= 0x21u && unit <= 0x7eu && unit != '_' && unit != '~' && unit != '%') {
        one[0] = (char)unit;
        put(one);
    } else {
        static const char HEX[] = "0123456789abcdef";
        int shift;
        put("%");
        for (shift = PG_WIDE ? 12 : 4; shift >= 0; shift -= 4) {
            one[0] = HEX[(unit >> shift) & 0xFu];
            put(one);
        }
    }
}

static void put_text(const TCH *units, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put_unit(units[i]);
    }
}

/* バッファを 'x' で埋めてから文字列を写す。 */
static void reset(void) {
    DWORD i;
    for (i = 0; i < SIZE; i++) {
        buf[i] = (TCH)FILL;
    }
    for (i = 0; i <= text_len; i++) {
        buf[i] = text[i];
    }
    SetLastError(MARK);
}

static void put_error(void) {
    DWORD error = GetLastError();
    if (error != MARK) {
        put("!");
        put_hex(error);
    }
}

static void put_buffer(void) {
    DWORD i;
    for (i = 0; i < SIZE; i++) {
        TCH want = i <= text_len ? text[i] : (TCH)FILL;
        if (buf[i] != want) {
            put_text(buf, text_len + 2 < SIZE ? text_len + 2 : SIZE);
            return;
        }
    }
    put("=");
}

static void put_place(const TCH *place, const TCH *from) {
    if (place == NULL) {
        put("N");
    } else {
        put_dec((DWORD)(place - from));
    }
}

static void field(const char *name) {
    put(" ");
    put(name);
    put(":");
}

static void put_bool(BOOL value) {
    put_dec((DWORD)value);
}

static void row(DWORD index) {
    BOOL r;
    PTCH p;
    int n;
    put("p");
    put_dec(index);
    put("=");
    put_text(text, text_len);

    field("rfs");
    reset();
    r = PG(PathRemoveFileSpec)(buf);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("ffn");
    reset();
    p = PG(PathFindFileName)(buf);
    put_place(p, buf);
    put_error();

    field("fe");
    reset();
    p = PG(PathFindExtension)(buf);
    put_place(p, buf);
    put_error();

    field("rb");
    reset();
    p = PG(PathRemoveBackslash)(buf);
    put_place(p, buf);
    put(",");
    put_buffer();
    put_error();

    field("ab");
    reset();
    p = PG(PathAddBackslash)(buf);
    put_place(p, buf);
    put(",");
    put_buffer();
    put_error();

    field("sp");
    reset();
    PG(PathStripPath)(buf);
    put_buffer();
    put_error();

    field("ir");
    reset();
    put_bool(PG(PathIsRelative)(buf));
    put_error();

    field("iu");
    reset();
    put_bool(PG(PathIsUNC)(buf));
    put_error();

    field("irt");
    reset();
    put_bool(PG(PathIsRoot)(buf));
    put_error();

    field("str");
    reset();
    r = PG(PathStripToRoot)(buf);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("sr");
    reset();
    p = PG(PathSkipRoot)(buf);
    put_place(p, buf);
    put_error();

    field("fnc");
    reset();
    p = PG(PathFindNextComponent)(buf);
    put_place(p, buf);
    put_error();

    field("dn");
    reset();
    n = PG(PathGetDriveNumber)(buf);
    put_int(n);
    put_error();

    field("rx");
    reset();
    PG(PathRemoveExtension)(buf);
    put_buffer();
    put_error();

    field("uq");
    reset();
    r = PG(PathUnquoteSpaces)(buf);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("rbl");
    reset();
    PG(PathRemoveBlanks)(buf);
    put_buffer();
    put_error();

    field("ifs");
    reset();
    put_bool(PG(PathIsFileSpec)(buf));
    put_error();

    field("ra");
    reset();
    PG(PathRemoveArgs)(buf);
    put_buffer();
    put_error();

    field("ga");
    reset();
    p = PG(PathGetArgs)(buf);
    put_place(p, buf);
    put_error();

    field("ius");
    reset();
    put_bool(PG(PathIsUNCServer)(buf));
    put_error();

    field("iuss");
    reset();
    put_bool(PG(PathIsUNCServerShare)(buf));
    put_error();

    field("qs");
    reset();
    r = PG(PathQuoteSpaces)(buf);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("ae");
    reset();
    r = PG(PathAddExtension)(buf, NULL);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("aet");
    reset();
    r = PG(PathAddExtension)(buf, DOT_T);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    field("re");
    reset();
    r = PG(PathRenameExtension)(buf, DOT_T);
    put_bool(r);
    put(",");
    put_buffer();
    put_error();

    put("\r\n");
}

void entry(void) {
    DWORD length;
    DWORD index = 0;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathgrid: start\r\n");
    for (length = 0; length <= LONGEST; length++) {
        DWORD count = 1;
        DWORD k;
        for (i = 0; i < length; i++) {
            count *= SYMBOLS;
        }
        for (k = 0; k < count; k++) {
            DWORD rest = k;
            for (i = 0; i < length; i++) {
                text[length - 1 - i] = ALPHABET[rest % SYMBOLS];
                rest /= SYMBOLS;
            }
            text[length] = 0;
            text_len = length;
            row(index);
            index++;
        }
    }
    for (i = 0; i < EXTRAS; i++) {
        const char *s = EXTRA[i];
        DWORD n = 0;
        while (s[n] != 0) {
            text[n] = s[n] == 'L' ? (TCH)LEAD : (TCH)(unsigned char)s[n];
            n++;
        }
        text[n] = 0;
        text_len = n;
        row(index);
        index++;
    }
    put("pathgrid: end\r\n");
    ExitProcess(42);
}

#endif
