/*
 * shlwapi のパスをつなぐ関数の格子 (guest/pathjoin.c は A、guest/pathjoinw.c は W)。`PJ_WIDE` を 0 か 1 にしてから読む。
 *
 * - `c<番号>=<文字列> <答え>,<書かれた列>`: PathCanonicalize。4 つの字 (`a` `\` `.` `:`) を長さ 0 から 5 まで並べた全ての文字列と、
 *   手で選んだ文字列。
 * - `j<番号>=<左>|<右> <PathCombine> <PathAppend>`: 5 つの字 (`a` `\` `.` `:` と先頭の字) を長さ 0 から 2 まで並べた文字列の全ての組
 *   と、手で選んだ文字列の全ての組。PathCombine は出力のポインタが返れば `p`、NULL なら `N`、他なら `?`。PathAppend は左の文字列を
 *   その場で伸ばす。
 * - `d<番号>=<文字列> <PathIsDirectory> <PathFileExists>`: どの Windows にもあるフォルダ、自分で作ったファイル (pathjoin.tmp)、無い名前と
 *   誤った名前。
 *
 * バッファは 'x' で埋めた 300 単位で、書かれた列は長さ + 2 単位までで、終わりの 0 より後で変わった単位も書く。最後のエラーは前に
 * 1234 にし、変わっていれば `!<16 進>`。字の書き方は 0x21 から 0x7E は (`%` `~` `|` を除き) そのまま、0 は `~`、先頭の字 (A は 0x83、
 * W は U+30BD) は `L`、他は `%<16 進>`。
 */
#ifndef SAKE_GUEST_PATHJOIN_H
#define SAKE_GUEST_PATHJOIN_H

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
IMPORT BOOL WINAPI PJ(PathIsDirectory)(const TCH *path);
IMPORT BOOL WINAPI PJ(PathFileExists)(const TCH *path);

#define MARK 1234u
#define SIZE 300u
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static const TCH SYMBOLS[5] = {'a', '\\', '.', ':', LEAD};

/* `^` は先頭の字、`#<数>` は `a` をその数だけ並べた列。 */
static const char *const EXTRA[] = {
    "C:\\dir\\sub\\..\\file.txt", "C:\\..", "C:\\..\\..\\a", "C:\\a\\..", "C:\\a\\.", "C:\\.\\a", "C:\\a\\...\\b", "C:\\a..\\b", "C:\\a.\\b",
    "C:\\..a\\b", "C:\\.a\\b", "C:/a/../b", "C:a\\..\\b", "C:..\\b", "C:.", "\\\\server\\share\\..\\a", "\\\\server\\share\\a\\..", "\\\\server\\..\\a",
    "\\\\server\\share\\a\\..\\..\\..", "\\\\?\\C:\\a\\..\\b", "\\\\.\\C:\\..", "..\\a", "..\\..\\a", "a\\..\\..\\b", ".\\a", "a\\b\\..\\..", "a\\b\\..\\c",
    "a\\..\\b\\..", "\\a\\..\\b", "\\..\\a", "a\\\\b", "a\\\\..\\b", "C:\\\\a", "C:\\a\\b\\", "C:\\a \\b", " C:\\a", "a\\. \\b", "a\\.. \\b", "^\\..\\a",
    "a\\^\\..\\b", "^\\^\\..", "a*b\\..\\?", "a.\\.", "a...", "C:\\a...", "C:\\a.txt.", "C:\\*.", "C:\\*.*", "a\\....", "a\\..\\", "a\\.\\", "#255", "#258", "#259", "#260",
    "C:\\#256", "C:\\#257", "C:\\#258", "#250\\..\\#250", "#259\\..", "a\\#256", "a\\#257", "a\\#258",
};

static const char *const LEFTS[] = {
    "", "C:\\", "C:", "C:\\dir", "C:\\dir\\", "C:\\dir\\sub", "\\\\server\\share", "\\\\server\\share\\", "\\\\server", "\\\\?\\C:\\dir", "dir", "dir\\", "\\dir",
    "C:/dir", "..", ".", "C:\\dir.", "C:\\^", "#250", "#257", "#258", "#259", "C:\\#256",
};
static const char *const RIGHTS[] = {
    "", "file", "file.txt", "\\file", "\\\\file", "\\\\server\\share\\f", "D:\\file", "D:", "D:file", ".", "..", "..\\file", "..\\..\\..\\file", ".\\file", "/file",
    "a\\..\\b", "file\\", "file ", " file", "^", "\\", "\\\\", "\\\\?\\D:\\f", "\\..\\x", "#8", "#1", "#2", "#258", "#259",
};
static const char *const PLACES[] = {
    "", "C:\\", "C:", "\\", ".", "..", "C:\\Windows", "C:\\Windows\\", "C:\\Windows\\\\", "C:\\windows", "C:/Windows", "pathjoin.tmp", "pathjoin.tmp\\", ".\\pathjoin.tmp", "PATHJOIN.TMP",
    "C:\\Windows\\no-such-file", "C:\\no-such-folder\\x", "C:\\Windows\\*", "C:\\Win*", "C:\\Windows\\.", "C:\\Windows\\System32\\..", "no-such-name",
    "\\Windows", "C:\\a|b", "C:\\a<b", "C:\\a\"b",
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
            to[at] = *from == '^' ? (TCH)LEAD : (TCH)*from;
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

/* `symbols` 個の字の、長さ 0 から `longest` までの並びの `index` 番目。最後を過ぎれば 0。 */
static BOOL spelled(TCH *to, DWORD index, DWORD symbols, DWORD longest) {
    DWORD length;
    DWORD total = 1;
    DWORD i;
    for (length = 0; length <= longest; length++) {
        if (index < total) {
            to[length] = 0;
            for (i = length; i != 0; i--) {
                to[i - 1u] = SYMBOLS[index % symbols];
                index /= symbols;
            }
            return TRUE;
        }
        index -= total;
        total *= symbols;
    }
    return FALSE;
}

static void nulls(void) {
    TCH *to;
    load(left, "C:\\dir");
    line_len = 0;
    add_text("null canonicalize ");
    fill();
    SetLastError(MARK);
    add_number((DWORD)PJ(PathCanonicalize)(buffer, NULL), 10);
    add(',');
    add_buffer();
    add_error();
    add(' ');
    SetLastError(MARK);
    add_number((DWORD)PJ(PathCanonicalize)(NULL, left), 10);
    add_error();
    add_text(" combine ");
    fill();
    SetLastError(MARK);
    to = PJ(PathCombine)(buffer, NULL, left);
    add(to == buffer ? 'p' : 'N');
    add_buffer();
    add_error();
    add(' ');
    fill();
    SetLastError(MARK);
    to = PJ(PathCombine)(buffer, left, NULL);
    add(to == buffer ? 'p' : 'N');
    add_buffer();
    add_error();
    add(' ');
    fill();
    SetLastError(MARK);
    to = PJ(PathCombine)(buffer, NULL, NULL);
    add(to == buffer ? 'p' : 'N');
    add_buffer();
    add_error();
    add(' ');
    SetLastError(MARK);
    to = PJ(PathCombine)(NULL, left, left);
    add(to == NULL ? 'N' : 'p');
    add_error();
    add_text(" append ");
    fill();
    load(buffer, "C:\\dir");
    SetLastError(MARK);
    add_number((DWORD)PJ(PathAppend)(buffer, NULL), 10);
    add(',');
    add_buffer();
    add_error();
    add(' ');
    SetLastError(MARK);
    add_number((DWORD)PJ(PathAppend)(NULL, left), 10);
    add_error();
    add_text(" directory ");
    SetLastError(MARK);
    add_number((DWORD)PJ(PathIsDirectory)(NULL), 10);
    add_error();
    add_text(" exists ");
    SetLastError(MARK);
    add_number((DWORD)PJ(PathFileExists)(NULL), 10);
    add_error();
    end_line();
}

void entry(void) {
    DWORD i;
    DWORD j;
    DWORD index;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathjoin: start\r\n");
    for (index = 0; spelled(left, index, 4, 5); index++) {
        canonicalize(index);
    }
    for (i = 0; i < COUNT(EXTRA); i++) {
        load(left, EXTRA[i]);
        canonicalize(index);
        index++;
    }
    index = 0;
    for (i = 0; spelled(left, i, 5, 2); i++) {
        for (j = 0; spelled(right, j, 5, 2); j++) {
            join(index);
            index++;
        }
    }
    for (i = 0; i < COUNT(LEFTS); i++) {
        for (j = 0; j < COUNT(RIGHTS); j++) {
            load(left, LEFTS[i]);
            load(right, RIGHTS[j]);
            join(index);
            index++;
        }
    }
    CloseHandle(CreateFileA("pathjoin.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL));
    for (i = 0; i < COUNT(PLACES); i++) {
        load(left, PLACES[i]);
        begin_line('d', i);
        add_units(left, length_of(left));
        add(' ');
        SetLastError(MARK);
        add_number((DWORD)PJ(PathIsDirectory)(left), 16);
        add_error();
        add(' ');
        SetLastError(MARK);
        add_number((DWORD)PJ(PathFileExists)(left), 16);
        add_error();
        end_line();
    }
    DeleteFileA("pathjoin.tmp");
    nulls();
    put("pathjoin: end\r\n");
    ExitProcess(42);
}

#endif
