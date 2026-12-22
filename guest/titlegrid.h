/*
 * comdlg32 の GetFileTitle の格子 (guest/titlegrid.c は A、guest/titlegridw.c は W)。`TG_WIDE` を 0 か 1 にしてから読む。
 *
 * 8 つの字 (`a` `\` `/` `:` `.` `*` `[` と、A では 0x83、W では U+30BD) を長さ 0 から 4 まで並べた全ての文字列と、手で選んだ
 * 文字列について、一行 `t<番号>=<文字列> <答え>,<バッファ>` を書く。答えは符号のある 10 進、バッファは 'x' で埋めた 300 単位に
 * 書かれた列 (変わらなければ `=`)。最後のエラーは前に 1234 にし、変わっていれば `!<値>`、CommDlgExtendedError が 0 でなければ
 * `?<値>`。
 *
 * `size<長さ>` はバッファの長さを変えた答え、`null<組>` は NULL の引数、`<名前> <始め>-<終わり>=<答え>` は型紙の `@` の所に一つの
 * 単位 (W は 1 から 0xFFFF、A は 1 から 0xFF) を入れた答えの、同じものが続く範囲 (入れた字と同じ所は `*`)。
 *
 * 字の書き方: 0x21 から 0x7E は (`%` を除き) そのまま、他は `%<16 進>`。
 */
#ifndef SAKE_GUEST_TITLEGRID_H
#define SAKE_GUEST_TITLEGRID_H

#include "out.h"

typedef unsigned short WORD;

#if TG_WIDE
typedef unsigned short TCH;
#define GetFileTitleT GetFileTitleW
#define LEAD 0x30BDu
#define LAST 0xFFFFu
#else
typedef unsigned char TCH;
#define GetFileTitleT GetFileTitleA
#define LEAD 0x83u
#define LAST 0xFFu
#endif

IMPORT short WINAPI GetFileTitleT(const TCH *file, TCH *title, WORD size);
IMPORT DWORD WINAPI CommDlgExtendedError(void);

#define MARK 1234u
#define SIZE 300u
#define SYMBOLS 8u
#define LONGEST 4u
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static const TCH ALPHABET[SYMBOLS] = {'a', '\\', '/', ':', '.', '*', '[', LEAD};

/* 手で選んだ文字列。`^` は先頭の字 (A 0x83、W U+30BD)、`#<数>` は `a` をその数だけ並べた列。 */
static const char *const EXTRA[] = {
    "C:\\dir\\file.txt", "C:\\dir\\file", "C:\\dir\\file.exe", "C:\\dir\\file.lnk", "C:\\dir\\file.tar.gz", "C:\\dir.d\\file", "file.txt", "file.",
    ".txt", "file .txt", "file.txt ", " file.txt", "a b.c d", "file]", "fi]le.txt", "[a].txt", "a?b", "a*b", "a\"b", "a<b", "a>b", "a|b", "C:", "C:\\",
    "C:a", "C:/a/b.txt", "\\\\server\\share", "\\\\server\\share\\", "\\\\server\\share\\a.b", "\\\\?\\C:\\a.b", "http://h/a.b", "a:b:c", "dir[1]\\a.b",
    "dir*\\a.b", "C:\\Windows", "C:\\Windows\\notepad.exe", "C:\\Windows\\win.ini", "NUL", "con.txt", "C:\\^\\\\a^\\^\\", "C:\\a^\\", "^\\", "a^\\b", "#8",
    "#12.txt", "#254", "#255", "#256", "#257", "#259", "#260", "#261", "#262", "#280", "C:\\#250.txt", "C:\\#252.txt", "C:\\#256.txt", "C:\\#260.txt",
};

typedef struct {
    const char *name;
    const char *pattern;
} Shape;
static const Shape SHAPES[] = {
    {"alone", "@"}, {"first", "@b"}, {"middle", "a@b"}, {"last", "a@"}, {"dir", "a@\\b"}, {"extension", "a.@"},
};

static TCH path[SIZE];
static TCH title[SIZE];
static char texts[2][1200];
static DWORD text_len;

static void add(DWORD row, char c) {
    if (text_len < sizeof(texts[0]) - 1u) {
        texts[row][text_len] = c;
        text_len++;
        texts[row][text_len] = 0;
    }
}

static void add_text(DWORD row, const char *s) {
    while (*s != 0) {
        add(row, *s);
        s++;
    }
}

static void add_number(DWORD row, DWORD value, DWORD base) {
    char digits[12];
    int at = 11;
    digits[11] = 0;
    do {
        DWORD digit = value % base;
        at--;
        digits[at] = (char)(digit < 10u ? '0' + digit : 'a' + digit - 10u);
        value /= base;
    } while (value != 0);
    add_text(row, digits + at);
}

static void add_units(DWORD row, const TCH *units, TCH unit) {
    while (*units != 0) {
        if (unit != 0 && *units == unit) {
            add(row, '*');
        } else if (*units > ' ' && *units < 0x7Fu && *units != '%') {
            add(row, (char)*units);
        } else {
            add(row, '%');
            add_number(row, *units, 16);
        }
        units++;
    }
}

static void ask(DWORD row, const TCH *file, TCH *out_title, WORD size, TCH unit) {
    DWORD i;
    DWORD error;
    DWORD dialog;
    int answer;
    for (i = 0; i < SIZE; i++) {
        title[i] = 'x';
    }
    title[SIZE - 1u] = 0;
    SetLastError(MARK);
    answer = GetFileTitleT(file, out_title, size);
    error = GetLastError();
    dialog = CommDlgExtendedError();
    if (answer < 0) {
        add(row, '-');
        answer = -answer;
    }
    add_number(row, (DWORD)answer, 10);
    add(row, ',');
    for (i = 0; i < SIZE - 1u && title[i] == 'x'; i++) {
    }
    if (i == SIZE - 1u) {
        add(row, '=');
    } else {
        add_units(row, title, unit);
    }
    if (error != MARK) {
        add(row, '!');
        add_number(row, error, 10);
    }
    if (dialog != 0) {
        add(row, '?');
        add_number(row, dialog, 16);
    }
}

static void flush(void) {
    add_text(0, "\r\n");
    put(texts[0]);
    text_len = 0;
}

static void copy_extra(const char *s) {
    DWORD at = 0;
    while (*s != 0) {
        if (*s == '#') {
            DWORD count = 0;
            s++;
            while (*s >= '0' && *s <= '9') {
                count = count * 10u + (DWORD)(*s - '0');
                s++;
            }
            while (count != 0) {
                path[at] = 'a';
                at++;
                count--;
            }
        } else {
            path[at] = *s == '^' ? (TCH)LEAD : (TCH)*s;
            at++;
            s++;
        }
    }
    path[at] = 0;
}

static void row(DWORD index) {
    text_len = 0;
    add(0, 't');
    add_number(0, index, 10);
    add(0, '=');
    add_units(0, path, 0);
    add(0, ' ');
    ask(0, path, title, SIZE - 1u, 0);
    flush();
}

static BOOL same_text(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void sweep(const Shape *shape) {
    DWORD unit;
    DWORD start = 1;
    DWORD current = 0;
    for (unit = 1; unit <= LAST + 1u; unit++) {
        if (unit <= LAST) {
            DWORD i;
            for (i = 0; shape->pattern[i] != 0; i++) {
                path[i] = shape->pattern[i] == '@' ? (TCH)unit : (TCH)shape->pattern[i];
            }
            path[i] = 0;
            text_len = 0;
            ask(current ^ 1u, path, title, SIZE - 1u, (TCH)unit);
        }
        if (unit != 1 && (unit > LAST || !same_text(texts[0], texts[1]))) {
            put(shape->name);
            put(" ");
            put_hex(start);
            put("-");
            put_hex(unit - 1u);
            put("=");
            put(texts[current]);
            put("\r\n");
            start = unit;
        }
        current ^= 1u;
    }
}

void entry(void) {
    DWORD index = 0;
    DWORD length;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("titlegrid: start\r\n");
    for (length = 0; length <= LONGEST; length++) {
        DWORD total = 1;
        DWORD code;
        for (i = 0; i < length; i++) {
            total *= SYMBOLS;
        }
        for (code = 0; code < total; code++) {
            DWORD rest = code;
            path[length] = 0;
            for (i = length; i != 0; i--) {
                path[i - 1u] = ALPHABET[rest % SYMBOLS];
                rest /= SYMBOLS;
            }
            row(index);
            index++;
        }
    }
    for (i = 0; i < COUNT(EXTRA); i++) {
        copy_extra(EXTRA[i]);
        row(index);
        index++;
    }
    for (i = 0; i <= 12u; i++) {
        text_len = 0;
        add_text(0, "size");
        add_number(0, i, 10);
        copy_extra("C:\\dir\\file.txt");
        add(0, ' ');
        ask(0, path, title, (WORD)i, 0);
        copy_extra("C:\\");
        add(0, ' ');
        ask(0, path, title, (WORD)i, 0);
        copy_extra("a^\\^");
        add(0, ' ');
        ask(0, path, title, (WORD)i, 0);
        flush();
    }
    copy_extra("C:\\dir\\file.txt");
    for (i = 0; i < 4u; i++) {
        text_len = 0;
        add_text(0, "null");
        add_number(0, i, 10);
        add(0, ' ');
        ask(0, i & 1u ? NULL : path, i & 2u ? NULL : title, SIZE - 1u, 0);
        add(0, ' ');
        ask(0, i & 1u ? NULL : path, i & 2u ? NULL : title, 0, 0);
        flush();
    }
    for (i = 0; i < COUNT(SHAPES); i++) {
        sweep(&SHAPES[i]);
    }
    put("titlegrid: end\r\n");
    ExitProcess(42);
}

#endif
