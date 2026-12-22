/*
 * shlwapi のパスをつなぐ関数の、接頭辞 (`\\?\`・`\\?\UNC\`・`\\?\Volume{GUID}`・`\\.\`) と ASCII でないドライブの文字、長さの端の行 (guest/pathpfx.c
 * は A、guest/pathpfxw.c は W)。行の書き方は guest/pathjoin.h の `c` と `j` と同じ。`PJ_WIDE` を 0 か 1 にしてから読む。
 */
#ifndef SAKE_GUEST_PATHPFX_H
#define SAKE_GUEST_PATHPFX_H

#include "out.h"

#if PJ_WIDE
typedef unsigned short TCH;
#define PJ(name) name##W
#define LEAD 0x30BDu
#else
typedef unsigned char TCH;
#define PJ(name) name##A
#define LEAD 0x83u
#endif

IMPORT BOOL WINAPI PJ(PathCanonicalize)(TCH *to, const TCH *path);
IMPORT TCH *WINAPI PJ(PathCombine)(TCH *to, const TCH *left, const TCH *right);
IMPORT BOOL WINAPI PJ(PathAppend)(TCH *path, const TCH *more);

#define MARK 1234u
#define SIZE 300u
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

/* `^` は先頭の字、`&` は 0xC9 (W では É、A の 932 では半角の片仮名)、`@` は 0xAA (W では ª)、`#<数>` は `a` をその数だけ並べた列。 */
static const char *const EXTRA[] = {
    "\\\\?\\UNC\\server\\share\\..\\a", "\\\\?\\UNC\\server\\share\\a\\..\\..\\..", "\\\\?\\unc\\server", "\\\\?\\UNC\\", "\\\\?\\UNC", "\\\\?\\UNC\\..", "\\\\?\\Unc\\a\\.", "\\\\?\\C:", "\\\\?\\C:a", "\\\\?\\C:\\..", "\\\\?\\C:\\a\\..\\..\\b", "\\\\?\\c:/a", "\\\\?\\C", "\\\\?\\", "\\\\?", "\\\\?a", "\\\\?\\a\\..\\b", "\\\\?\\..", "\\\\?\\.", "\\\\?\\1:\\a", "\\\\?\\C:\\#255", "\\\\?\\C:\\#256", "\\\\?\\C:\\#257", "\\\\?\\C:\\#250\\..\\#250", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\a\\..\\b", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\..", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\a\\..\\..\\b", "\\\\?\\volume{12345678-9abc-def0-1234-56789abcdef0}\\a", "\\\\?\\Volume{1}\\a\\..\\..", "\\\\.\\C:\\..", "\\\\.\\UNC\\a\\..", "\\\\.\\pipe\\..\\a", "\\??\\C:\\..\\a", "\\\\\\a\\..", "\\\\\\\\a", "\\\\a\\\\..", "&:", "&:\\..", "&:\\.", "&:\\a\\..", "@:", "@:\\..", "@:\\.", "C:\\..\\..", "C:\\.\\..\\.", "\\\\a\\b\\..\\..\\c", "\\\\a\\..\\..\\c", "a\\..\\..\\..\\c", "#200\\#100\\..", "#200\\#50\\#50\\..\\#8", "#130\\#127\\", "#130\\#128\\", "#130\\#128\\a", "#130\\#128\\..", "#130\\#127\\..\\..",
};

static const char *const LEFTS[] = {
    "", "C:\\dir\\sub", "\\\\?\\UNC\\server\\share\\dir", "\\\\?\\UNC\\server", "\\\\?\\C:", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\dir", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}", "\\\\?\\Volume{1}\\dir", "\\\\?\\dir", "\\\\.\\C:\\dir", "&:\\dir", "&:", "@:\\dir", "\\\\\\server\\share\\dir", "\\\\server\\\\share\\dir",
};
static const char *const RIGHTS[] = {
    "file", "\\file", "\\\\file\\x", "\\\\\\file", "\\\\\\\\file", "\\\\?\\UNC\\srv\\shr\\f", "\\\\?\\unc", "\\\\?\\D:", "\\\\?\\file", "\\\\?\\Volume{12345678-9abc-def0-1234-56789abcdef0}\\f", "\\\\?\\Volume{1}", "\\\\.\\D:\\f", "&:\\f", "&:f", "&:", "@:\\f", "\\\\?", "\\\\", "\\..\\..\\x", "\\?\\x",
};

static TCH left[400];
static TCH right[400];
static TCH buffer[400];
static char line_text[2000];
static DWORD line_len;

static void add(char c) {
    if (line_len < sizeof(line_text) - 1u) {
        line_text[line_len] = c;
        line_len++;
        line_text[line_len] = 0;
    }
}

static void add_text(const char *s) {
    while (*s != 0) {
        add(*s);
        s++;
    }
}

static void add_number(DWORD value, DWORD base) {
    char digits[12];
    int at = 11;
    digits[11] = 0;
    do {
        DWORD digit = value % base;
        at--;
        digits[at] = (char)(digit < 10u ? '0' + digit : 'a' + digit - 10u);
        value /= base;
    } while (value != 0);
    add_text(digits + at);
}

static void add_unit(TCH unit) {
    if (unit == 0) {
        add('~');
    } else if (unit == LEAD) {
        add('L');
    } else if (unit > ' ' && unit < 0x7Fu && unit != '%' && unit != '~' && unit != '|' && unit != 'L') {
        add((char)unit);
    } else {
        add('%');
        add_number(unit, 16);
    }
}

/* 文字列。`a` が 9 つ以上続けば `#<数>#`。 */
static void add_units(const TCH *units, DWORD len) {
    DWORD i = 0;
    while (i < len) {
        DWORD run = 0;
        while (i + run < len && units[i + run] == 'a') {
            run++;
        }
        if (run > 8u) {
            add('#');
            add_number(run, 10);
            add('#');
            i += run;
        } else {
            add_unit(units[i]);
            i++;
        }
    }
}

static DWORD length_of(const TCH *units) {
    DWORD len = 0;
    while (units[len] != 0) {
        len++;
    }
    return len;
}

static void load(TCH *to, const char *from) {
    DWORD at = 0;
    while (*from != 0) {
        if (*from == '#') {
            DWORD count = 0;
            from++;
            while (*from >= '0' && *from <= '9') {
                count = count * 10u + (DWORD)(*from - '0');
                from++;
            }
            while (count != 0) {
                to[at] = 'a';
                at++;
                count--;
            }
        } else {
            to[at] = *from == '^' ? (TCH)LEAD : *from == '&' ? (TCH)0xC9 : *from == '@' ? (TCH)0xAA : (TCH)*from;
            at++;
            from++;
        }
    }
    to[at] = 0;
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < 400u; i++) {
        buffer[i] = 'x';
    }
    buffer[399] = 0;
}

/* `from` 単位目から後の、変わった所の終わりまで。 */
static void add_buffer(void) {
    DWORD end = 399u;
    while (end != 0 && buffer[end - 1u] == 'x') {
        end--;
    }
    if (end == 0) {
        add('=');
    } else {
        add_units(buffer, end);
    }
}

static void add_error(void) {
    DWORD error = GetLastError();
    if (error != MARK) {
        add('!');
        add_number(error, 16);
    }
}

static void begin_line(char kind, DWORD index) {
    line_len = 0;
    add(kind);
    add_number(index, 10);
    add('=');
}

static void end_line(void) {
    add_text("\r\n");
    put(line_text);
}

static void canonicalize(DWORD index) {
    BOOL answer;
    begin_line('c', index);
    add_units(left, length_of(left));
    add(' ');
    fill();
    SetLastError(MARK);
    answer = PJ(PathCanonicalize)(buffer, left);
    add_number((DWORD)answer, 10);
    add(',');
    add_buffer();
    add_error();
    end_line();
}

static void join(DWORD index) {
    TCH *to;
    BOOL answer;
    DWORD i;
    begin_line('j', index);
    add_units(left, length_of(left));
    add('|');
    add_units(right, length_of(right));
    add(' ');
    fill();
    SetLastError(MARK);
    to = PJ(PathCombine)(buffer, left, right);
    add(to == buffer ? 'p' : to == NULL ? 'N' : '?');
    add(',');
    add_buffer();
    add_error();
    add(' ');
    fill();
    for (i = 0; i <= length_of(left); i++) {
        buffer[i] = left[i];
    }
    SetLastError(MARK);
    answer = PJ(PathAppend)(buffer, right);
    add_number((DWORD)answer, 10);
    add(',');
    add_buffer();
    add_error();
    end_line();
}

void entry(void) {
    DWORD i;
    DWORD j;
    DWORD index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathpfx: start\r\n");
    index = 0;
    for (i = 0; i < COUNT(EXTRA); i++) {
        load(left, EXTRA[i]);
        canonicalize(index);
        index++;
    }
    index = 0;
    for (i = 0; i < COUNT(LEFTS); i++) {
        for (j = 0; j < COUNT(RIGHTS); j++) {
            load(left, LEFTS[i]);
            load(right, RIGHTS[j]);
            join(index);
            index++;
        }
    }
    put("pathpfx: end\r\n");
    ExitProcess(42);
}

#endif
