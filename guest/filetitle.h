/*
 * comdlg32 の GetFileTitle の格子 (guest/filetitle.c は A、guest/filetitlew.c は W)。`TG_WIDE` を 0 か 1 にしてから読む。
 *
 * 7 つの字 (`a` `\` `/` `.` `*` `[` と、A では 0x83、W では U+30BD) を長さ 0 から 4 まで並べた全ての文字列と、手で選んだ
 * 文字列について、一行 `t<番号>=<文字列> <答え>,<バッファ>` を書く。答えは符号のある 10 進、バッファは 'x' で埋めた 300 単位に
 * 書かれた列 (変わらなければ `=`)。最後のエラーは前に 1234 にし、変わっていれば `!<値>`。
 *
 * `first` は、プロセスで初めの呼び出し (空の道筋) と、続けてもう一度の答え。
 *
 * 問うのは答えがどの Windows でも同じ形の道筋 (`plain`) だけ: 根のドライブ `X:\` か相対で、空の部分と `.` だけの部分と、他の `:` が
 * 無く、相対は 256 単位、根からは 259 単位まで。他の形の答えはドライブの名前や窓口の設定で変わる。
 *
 * `size<長さ>` はバッファの長さを変えた答え、`null<組>` は NULL の引数、`<名前> <始め>-<終わり>=<答え>` は型紙の `@` の所に一つの
 * 単位 (A は 1 から 0xFF、W は `alone` と `middle` が 1 から 0xFFFF で、他は 0x2FF まで) を入れた答えの、同じものが続く範囲 (入れた字と同じ所は `*`、問わない形は `-`)。
 *
 * 字の書き方: 0x21 から 0x7E は (`%` と `*` を除き) そのまま、他は `%<16 進>`。
 */
#ifndef SAKE_GUEST_FILETITLE_H
#define SAKE_GUEST_FILETITLE_H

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
IMPORT BOOL WINAPI IsDBCSLeadByte(unsigned char byte);

#define MARK 1234u
#define SIZE 300u
/* 範囲の行が埋めて調べるバッファの長さ (名前は 4 単位まで)。 */
#define SHORT 16u
#define SYMBOLS 7u
#define LONGEST 4u
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static const TCH ALPHABET[SYMBOLS] = {'a', '\\', '/', '.', '*', '[', LEAD};

/* 手で選んだ文字列。`^` は先頭の字 (A 0x83、W U+30BD)、`#<数>` は `a` をその数だけ並べた列。 */
static const char *const EXTRA[] = {
    "C:\\dir\\file.txt", "C:\\dir\\file", "C:\\dir\\file.exe", "C:\\dir\\file.lnk", "C:\\dir\\file.tar.gz", "C:\\dir.d\\file", "file.txt", "file.",
    ".txt", "file .txt", "file.txt ", " file.txt", "a b.c d", "file]", "fi]le.txt", "[a].txt", "a?b", "a*b", "a\"b", "a<b", "a>b", "a|b",
    "c:\\a", "z:\\a.b", "dir[1]\\a.b", "dir*\\a.b", "C:\\Windows\\notepad.exe", "C:\\Windows\\win.ini", "NUL", "con.txt", "C:\\a^\\", "^\\", "a^\\b",
    "a.lnk", "a.LNK", "a.Lnk.", "a.lnk\\", ".lnk", "a.lnk.lnk", "a.b.lnk", "a.lnk ", "a lnk", "alnk", "a.lnkx", "a.lnk\\b", "a.lnk*", "C:\\a\\b.\\", "a.\\", "a..\\",
    "a..", "a. .", "a . ", " ", "a ", "a\\ ", " .", ". ", "/", "a/b.txt", "a/b/", "a/.", "a/b.", "a/b.lnk", "C:\\a.", "C:\\a..", "C:\\a*.", "C:\\a.lnk.", "C:\\b\\a.", "a.url", "a.PIF", "a.scf", "a.library-ms", "a.search-ms",
    "a.searchconnector-ms", "a.searchConnector-ms", "a.website", "a.appref-ms", "a.desklink", "a.mapimail", "a.zfsendtotarget", "a.mydocs", "a.accountpicture-ms", "a.shb",
    "a.dll", "a.jpg", "a.html", "a.zip", "a\\.lnk", "a/.lnk", ".url", "a.url.txt", "a.{645FF040-5081-101B-9F08-00AA002F954E}", "a.{x}", "C:\\Users", "C:\\Program Files\\", "desktop.ini",
    "%TEMP%", "#8", "#12.txt",
    "#254", "#255", "#256", "#250.lnk", "#252\\bcd", "C:\\#250.txt", "C:\\#252.txt", "C:\\#250.lnk", "C:\\#252.", "C:\\#255\\", "C:\\#253", "C:\\#256", "C:\\#128\\#127",
};

typedef struct {
    const char *name;
    const char *pattern;
    BOOL whole; /* W で全ての単位を入れるか */
} Shape;
static const Shape SHAPES[] = {
    {"alone", "@", TRUE}, {"first", "@b", FALSE}, {"middle", "a@b", TRUE}, {"last", "a@", FALSE}, {"dir", "a@\\b", FALSE}, {"extension", "a.@q9", FALSE},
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
        } else if (*units > ' ' && *units < 0x7Fu && *units != '%' && *units != '*') {
            add(row, (char)*units);
        } else {
            add(row, '%');
            add_number(row, *units, 16);
        }
        units++;
    }
}

/* `width` 単位を埋めて呼び、答えの列を `row` に足す。 */
static void ask(DWORD row, const TCH *file, TCH *out_title, WORD size, TCH unit, DWORD width) {
    DWORD i;
    DWORD error;
    int answer;
    for (i = 0; i < width; i++) {
        title[i] = 'x';
    }
    title[width - 1u] = 0;
    SetLastError(MARK);
    answer = GetFileTitleT(file, out_title, size);
    error = GetLastError();
    if (answer < 0) {
        add(row, '-');
        answer = -answer;
    }
    add_number(row, (DWORD)answer, 10);
    add(row, ',');
    for (i = 0; i < width - 1u && title[i] == 'x'; i++) {
    }
    if (i == width - 1u) {
        add(row, '=');
    } else {
        add_units(row, title, unit);
    }
    if (error != MARK) {
        add(row, '!');
        add_number(row, error, 10);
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

/* `path` の `at` の単位の長さ (A の既定のコードページの 2 バイトの字は、2 バイト目が 0 でなければ 2)。 */
static DWORD step(DWORD at) {
#if TG_WIDE
    (void)at;
    return 1;
#else
    return IsDBCSLeadByte(path[at]) && path[at + 1u] != 0 ? 2u : 1u;
#endif
}

/* 答えがどの Windows でも同じ形の道筋か (上の注)。 */
static BOOL plain(void) {
    TCH letter = (TCH)(path[0] | 0x20u);
    DWORD start = letter >= 'a' && letter <= 'z' && path[1] == ':' && path[2] == '\\' ? 3u : 0u;
    DWORD at = start;
    BOOL named = FALSE;
    while (path[at] != 0) {
        if (path[at] == ':' || (path[at] == '\\' && !named)) {
            return FALSE;
        }
        if (path[at] == '\\') {
            named = path[at + 1u] == 0;
        } else if (path[at] != '.') {
            named = TRUE;
        }
        at += step(at);
    }
    return named && at <= (start == 0 ? 256u : 259u);
}

static void row(DWORD index) {
    if (!plain()) {
        return;
    }
    text_len = 0;
    add(0, 't');
    add_number(0, index, 10);
    add(0, '=');
    add_units(0, path, 0);
    add(0, ' ');
    ask(0, path, title, SIZE - 1u, 0, SIZE);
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
    DWORD last = LAST == 0xFFFFu && !shape->whole ? 0x2FFu : LAST;
    DWORD start = 1;
    DWORD current = 0;
    for (unit = 1; unit <= last + 1u; unit++) {
        if (unit <= last) {
            DWORD i;
            for (i = 0; shape->pattern[i] != 0; i++) {
                path[i] = shape->pattern[i] == '@' ? (TCH)unit : (TCH)shape->pattern[i];
            }
            path[i] = 0;
            text_len = 0;
            if (plain()) {
                ask(current ^ 1u, path, title, SHORT - 1u, (TCH)unit, SHORT);
            } else {
                texts[current ^ 1u][0] = '-';
                texts[current ^ 1u][1] = 0;
            }
        }
        if (unit != 1 && (unit > last || !same_text(texts[0], texts[1]))) {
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
    put("filetitle: start\r\n");
    text_len = 0;
    add_text(0, "first ");
    ask(0, path, title, SIZE - 1u, 0, SIZE);
    add(0, ' ');
    ask(0, path, title, SIZE - 1u, 0, SIZE);
    flush();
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
        ask(0, path, title, (WORD)i, 0, SIZE);
        /* A の足りない大きさは、道筋の終わりが名前でなければ、要る大きさでない数を返す。 */
        if (TG_WIDE || i >= 4u) {
            copy_extra("a.lnk");
            add(0, ' ');
            ask(0, path, title, (WORD)i, 0, SIZE);
            copy_extra("a\\bc\\");
            add(0, ' ');
            ask(0, path, title, (WORD)i, 0, SIZE);
        }
        flush();
    }
    copy_extra("C:\\dir\\file.txt");
    text_len = 0;
    add_text(0, "large ");
    ask(0, path, title, 0x7FFFu, 0, SIZE);
    add(0, ' ');
    ask(0, path, title, 0x8000u, 0, SIZE);
    add(0, ' ');
    ask(0, path, title, 0xFFFFu, 0, SIZE);
    flush();
    for (i = 0; i < 4u; i++) {
        text_len = 0;
        add_text(0, "null");
        add_number(0, i, 10);
        add(0, ' ');
        ask(0, i & 1u ? NULL : path, i & 2u ? NULL : title, SIZE - 1u, 0, SIZE);
        add(0, ' ');
        ask(0, i & 1u ? NULL : path, i & 2u ? NULL : title, 0, 0, SIZE);
        flush();
    }
    path[0] = 0;
    text_len = 0;
    add_text(0, "empty ");
    ask(0, path, title, SIZE - 1u, 0, SIZE);
    add(0, ' ');
    ask(0, path, title, 0, 0, SIZE);
    add(0, ' ');
    ask(0, path, NULL, SIZE - 1u, 0, SIZE);
    flush();
    for (i = 0; i < COUNT(SHAPES); i++) {
        sweep(&SHAPES[i]);
    }
    put("filetitle: end\r\n");
    ExitProcess(42);
}

#endif
