/*
 * shlwapi のパスの関数の格子 (guest/pathgrid.c は A、guest/pathgridw.c は W)。`PG_WIDE` を 0 か 1 にしてから読む。
 *
 * 6 つの字 (`a` `\` `/` `:` `.` と、A では 0x83 (932 の先頭のバイト)、W では U+30BD) を長さ 0 から 4 まで並べた全ての
 * 文字列 (1555 個) と、手で選んだ文字列 (`EXTRA`) について、一つの文字列ごとに一行 `p<番号>=<文字列> <関数>:<結果> ...`
 * を書く。各関数は 'x' で埋めた 300 単位のバッファへ写した文字列に呼び、返り値 (ポインタは初めからの単位の数、NULL は N)
 * と、書き換えたバッファ (変わらなければ `=`、変われば文字列の長さ + 2 単位まで) を書く。各呼び出しの前に最後のエラーを
 * 1234 にし、変わっていれば `!<16 進>` を足す。
 *
 * 格子の前に、一度だけの準備の後の最後のエラーを `warm=` の行に書く (下の entry)。
 *
 * 字の書き方: 0x21-0x7e は (`_` `~` `%` と、先頭の字の印と紛れる `L` を除き) そのまま、空白は `_`、0 は `~`、A の 0x83 と W の U+30BD は `L`、他は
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

/* 手で選んだ文字列 (A では 0x83 0x5C が 932 のソ。W では L を U+30BD にする)。ASCII だけで書く。`L` は先頭の字 (A 0x83、
 * W U+30BD)、`` ` `` は é (A 0xE9、W U+00E9)、`^` は全角の Ａ (A は 932 の 0x82 0x60、W U+FF21)。`#<数>` は `a` をその数だけ
 * 並べた文字列。 */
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
    "a  b",
    "a ",
    " a",
    " ",
    "   ",
    "a b ",
    "\"a b\" c",
    "\"a b c",
    "a.b c",
    "a .b",
    ".a.b",
    "\\\\?",
    "\\\\?\\",
    "\\\\?\\a",
    "\\\\?\\a\\b",
    "\\\\?\\C:a",
    "\\\\?\\c:\\a",
    "\\\\?\\UNC",
    "\\\\?\\UNC\\",
    "\\\\?\\UNC\\a",
    "\\\\?\\unc\\a\\b\\c",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\dir",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}",
    "\\\\.",
    "\\\\.\\",
    "\\\\.\\a",
    "\\\\.\\a\\b",
    "\\\\.\\a\\b\\c",
    "\\\\a\\b\\c\\d",
    "\\\\a\\b\\c\\",
    "\\\\a\\\\b",
    "\\\\\\\\a\\b",
    "\\\\server\\share\\dir\\",
    "C:\\a\\..\\b",
    "`:\\a",
    "`:",
    "^:\\a",
    "a:b:c",
    "a:\\b:c",
    "C:\\a:b",
    "C:\\a:b\\c",
    "#257",
    "#258",
    "#259",
    "#260",
    "`:\\",
    "\\\\?\\volume{12345678-1234-1234-1234-123456789abc}\\dir",
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abg}\\dir",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}a",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\a\\b",
    "\\\\?\\Volume{1234567-81234-1234-1234-123456789abc}",
};
#define EXTRAS (sizeof EXTRA / sizeof EXTRA[0])

#if PG_WIDE
/* W だけで、ドライブの文字になりうる字を確かめる: 各単位 u について `u:\a` と `u:\` の 2 行 (ASCII でない字。A の関数は
 * ASCII の英字だけをドライブの文字とする)。 */
static const unsigned short DRIVE_UNITS[] = {
    0x00AA, 0x00B5, 0x00BA, 0x00C0, 0x00D7, 0x00DF, 0x00E9, 0x00F7, 0x00FF, 0x0100, 0x0131, 0x017F, 0x03B1, 0x0410,
    0x2160, 0x212A, 0x24B6, 0x30A2, 0x4E00, 0xFF21, 0xFF41,
};
#define DRIVE_UNIT_COUNT (sizeof DRIVE_UNITS / sizeof DRIVE_UNITS[0])

/* W だけで、`\\?\Volume{GUID}` の根の名前と GUID の字の大小を確かめる文字列 (A の関数は `\\?\` を根としない)。 */
static const char *const VOLUMES[] = {
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789abc}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\vOlUmE{12345678-1234-1234-1234-123456789abc}",
    "\\\\?\\Volume{01234567-89ab-cdef-0123-456789abcdef}",
    "\\\\?\\Volume{01234567-89AB-CDEF-0123-456789ABCDEF}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\\\a",
    "\\\\.\\Volume{12345678-1234-1234-1234-123456789abc}\\a",
    "\\\\?\\volume{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\vOlUmE{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789abC}",
    "\\\\?\\VOLUME{A2345678-1234-1234-1234-123456789abc}",
    "\\\\?\\VOLUME{12345678-ABCD-1234-1234-123456789abc}",
    "\\\\?\\vOLUME{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\VOLUMe{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\VolumE{12345678-1234-1234-1234-123456789ABC}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789AbC}",
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789aBc}",
    "\\\\?\\VOLUME{01234567-89ab-cdef-0123-456789abcdef}",
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789012}",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789012}",
    "\\\\?\\VOLUME{12345678-1234-1234-1234-123456789ABC}\\a",
    "\\\\?\\Volume{12345678-1234-1234-1234-123456789ABC}\\a",
};
#define VOLUME_COUNT (sizeof VOLUMES / sizeof VOLUMES[0])
#endif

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
    } else if (unit >= 0x21u && unit <= 0x7eu && unit != '_' && unit != '~' && unit != '%' && unit != 'L') {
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
    /* 一度だけの準備: 空でない文字列の初めの呼び出しが最後のエラーを変えることがある (A の関数。どの関数で変わるかは
     * Windows の版で違う)。二つ続けて呼んでから一度だけ書き、格子は準備の後に測る。 */
    text[0] = 'a';
    text[1] = 0;
    text_len = 1;
    reset();
    PG(PathRemoveFileSpec)(buf);
    for (i = 0; i <= text_len; i++) {
        buf[i] = text[i];
    }
    PG(PathFindFileName)(buf);
    put("warm=");
    put_hex(GetLastError());
    put("\r\n");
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
        if (s[0] == '#') {
            DWORD count = 0;
            DWORD k;
            for (k = 1; s[k] != 0; k++) {
                count = count * 10u + (DWORD)(s[k] - '0');
            }
            for (n = 0; n < count; n++) {
                text[n] = 'a';
            }
        } else {
            DWORD k;
            for (k = 0; s[k] != 0; k++) {
                if (s[k] == 'L') {
                    text[n++] = (TCH)LEAD;
                } else if (s[k] == '`') {
                    text[n++] = (TCH)0xE9u;
                } else if (s[k] == '^') {
#if PG_WIDE
                    text[n++] = (TCH)0xFF21u;
#else
                    text[n++] = (TCH)0x82u;
                    text[n++] = (TCH)0x60u;
#endif
                } else {
                    text[n++] = (TCH)(unsigned char)s[k];
                }
            }
        }
        text[n] = 0;
        text_len = n;
        row(index);
        index++;
    }
#if PG_WIDE
    for (i = 0; i < DRIVE_UNIT_COUNT * 2u; i++) {
        text[0] = DRIVE_UNITS[i / 2u];
        text[1] = ':';
        text[2] = '\\';
        text[3] = 'a';
        text_len = (i % 2u == 0) ? 4u : 3u;
        text[text_len] = 0;
        row(index);
        index++;
    }
    for (i = 0; i < VOLUME_COUNT; i++) {
        DWORD k;
        for (k = 0; VOLUMES[i][k] != 0; k++) {
            text[k] = (TCH)(unsigned char)VOLUMES[i][k];
        }
        text[k] = 0;
        text_len = k;
        row(index);
        index++;
    }
#endif
    put("pathgrid: end\r\n");
    ExitProcess(42);
}

#endif
