/*
 * shlwapi の URL の関数が文字ごとにどう答えるかの格子 (guest/urlchars.c は A、guest/urlcharsw.c は W)。`UG_WIDE` を 0 か 1 にしてから
 * 読む。
 *
 * `<名前> <始め>-<終わり>=<結果>`: 型紙の `@` の所に一つの文字 (W は 1 から 0xFFFF の単位、A は 1 から 0xFF のバイトと、0x83 の後に 1
 * から 0xFF のバイト) を入れて問い、同じ結果の続く範囲を一行にする。結果の中で入れた文字と同じ所は `*`、`%` と入れた文字の 16 進二桁の
 * 所は `%*`、他の印字できない単位は `{16 進}`。
 *
 * `file <パス>=<結果>`: `c:` の後の長さ 0 から 4 の列と `\\` の後の長さ 0 から 3 の列の全て (字は `a#?%.\/ `) と、手で選んだパスの
 * UrlApplyScheme(URL_APPLY_GUESSFILE)。`name`・`host`: スキームの名前と宛先の形ごとの UrlGetPart の部分 1 から 6。`long <長さ>`: 長い URL。どの呼び出しも前に最後のエラーを 1234 にし、変わっていれば `!<値>`。
 */
#ifndef SAKE_GUEST_URLCHARS_H
#define SAKE_GUEST_URLCHARS_H

#include "out.h"

#if UG_WIDE
typedef unsigned short TCH;
#define UG(name) name##W
#define LAST 0xFFFFu
#else
typedef unsigned char TCH;
#define UG(name) name##A
#define LAST 0xFFu
#endif

IMPORT LONG WINAPI UG(UrlGetPart)(const TCH *url, TCH *part, DWORD *size, DWORD which, DWORD flags);
IMPORT LONG WINAPI UG(UrlApplyScheme)(const TCH *url, TCH *applied, DWORD *size, DWORD flags);

#define MARK 1234u
#define SIZE 6000u
#define APPLY 16u

typedef struct {
    const char *name;
    const char *pattern;
    /* UrlGetPart の部分。APPLY を足した値は UrlApplyScheme の旗 */
    DWORD ask;
} Shape;

static const Shape SHAPES[] = {
    {"scheme-first", "@b:x", 1},
    {"scheme-middle", "a@b:x", 1},
    {"scheme-last", "ab@:x", 1},
    {"scheme-before", "@http://h", 1},
    {"host-start", "http:@/h/x", 2},
    {"host-second", "http:/@h/x", 2},
    {"host", "http://a@b/", 2},
    {"host-tail", "http://h@b:1", 2},
    {"file-host", "file://a@b/", 2},
    {"file-drive", "file://@:/", 2},
    {"file-drive-end", "file://c:@b/", 2},
    {"user", "http://a@b:c@@h", 3},
    {"password", "http://u:a@b@@h", 4},
    {"port", "http://h:1@2/", 5},
    {"query", "http://h?a@b", 6},
    {"query-plain", "a@b?c", 6},
    {"default", "@h", APPLY + 1u},
    {"default-second", "/@h", APPLY + 1u},
    {"default-scheme", "a@b:x", APPLY + 1u},
    {"guess-before", "@www.a", APPLY + 2u},
    {"guess-www", "www@a", APPLY + 2u},
    {"guess-in", "ww@.a", APPLY + 2u},
    {"guess-ftp", "ftp@a", APPLY + 2u},
    {"guess-home", "home@a", APPLY + 2u},
    {"guess-mosaic", "mosaic@a", APPLY + 2u},
    {"drive", "@:\\a", APPLY + 4u},
    {"drive-colon", "c@\\a", APPLY + 4u},
    {"unc", "\\@a", APPLY + 4u},
    {"file", "c:\\a@b", APPLY + 4u},
    {"file-unc", "\\\\a@b", APPLY + 4u},
    {"file-end", "c:\\a@", APPLY + 4u},
    {"unc-end", "\\\\a\\@", APPLY + 4u},
    {"unc-drive", "\\\\@:b", APPLY + 4u},
    {"unc-second", "\\\\@a", APPLY + 4u},
    {"fragment", "c:\\a.htm#b@c", APPLY + 4u},
    {"fragment-end", "c:\\a?#b@", APPLY + 4u},
    {"extension-dot", "c:\\a@htm#b", APPLY + 4u},
    {"extension-first", "c:\\a.@tm#b", APPLY + 4u},
    {"extension-last", "c:\\a.ht@#b", APPLY + 4u},
    {"bracket", "http://[a@b]:1/", 2},
    {"bracket-after", "http://[a]@b", 2},
    {"bracket-port", "http://[a]@b", 5},
    {"file-bar", "file://@|/", 2},
    {"unc-bar", "\\\\@|b", APPLY + 4u},
    {"drive-bar", "@|\\a", APPLY + 4u},
};
static const char ALPHABET[] = {'a', '#', '?', '%', '.', '\\', '/', ' '};
static const char *const PATHS[] = {
    "c:\\a.htm#b", "c:\\a.html#b", "c:\\a.HTM#b", "c:\\a.txt#b", "c:\\a.htm#b?c", "c:\\a.htm?b#c", "c:\\a.htm#b#c", "c:\\a#b.htm", "c:\\a#b.htm#c",
    "c:\\a.htm\\b#c", "c:\\a.xml#b", "c:\\a.stm#b", "c:\\a.shtml#b", "c:\\a.asp#b", "c:\\a.mht#b", "c:\\a.xsl#b", "c:\\a.doc#b", "c:\\a.htmx#b",
    "c:\\a.ht#b", "c:\\.htm#b", "c:.htm#b", "\\\\s\\a.htm#b", "\\\\s\\a#b", "c:/a.htm#b", "file://c:\\a.htm#b", "file:\\\\\\c:\\a", "file:///c:\\a#b",
    "file:c:\\a", "file:/c:\\a", "file://s\\a", "file:////s/a", "FILE://\\\\s\\a", "c:\\a\\..\\b", "c:\\..\\b", "c:\\a\\.\\b", "c:\\a\\b\\..", "\\\\s\\..\\b",
    "c:\\%41", "c:\\%zz", "c:\\a b\\c", "c:\\a?b?c", "c:|\\a", "c|\\a", "c:\\ a", "c:\\a ", "c:\\\\a", "\\\\?\\c:\\a", "\\\\.\\a", "\\\\s", "\\\\s\\", "\\\\\\a",
    "\\\\\b|", "\\\\\b|b", "\\\\\b|\\c", "\\\\\b|b#c", "\\\\\b|b.htm#c", "\\\\\b|b?c", "\\\\\b||", "\\\\\b\b|b", "\\\\\b\t|b", "\\\\\t\b|b", "\\\\a\b|b", "\\\\s\\\b|b",
    "\\\\\b:b", "\\\\\b|/..", "\\\\\b|\\.", "c:\\\b|b", "c:\b|b", "c:\\a\b|", "\\\\\\\\\b|b", "\\\\a|b", "\\\\\t||b", "\\\\\a|b", "\\\\ |b", "\\\\s|b\\c",
};
static const char *const NAMES[] = {
    "ftp", "http", "gopher", "mailto", "news", "nntp", "telnet", "wais", "file", "mk", "https", "shell", "snews", "local", "javascript", "vbscript",
    "about", "res", "MAILTO", "Http", "hcp", "ms-its", "ms-help", "ms-shell-rooted", "ms-shell-idlist", "search", "search-ms", "knownfolder", "urn",
    "data", "ws", "wss", "sip", "tel", "ldap", "mms", "rtsp", "irc", "imap", "pop", "smb", "ssh", "httpx", "aa",
};
static const char *const HOSTS[] = {
    "http://[::1", "http://[::1]", "http://[::1]x:80/", "http://a[b]:80", "http://a[b:c]:80", "http://u:p@[::1]:80", "http://[]:1", "http://[a:b/c]:d",
    "http://[a@b]:1", "http://[:@h:1", "file://[::1]/a", "http://a:b:c@d:e:f/", "http://@h", "http://:@h", "http://h:", "http://@", "http://a@:1", "http://",
    "http://:1", "ftp://u@h@i:1", "news://h/a?b", "news:a?b", "http:\\/h", "http:/\\h", "HTTP://H:1/A?B#C", "http://h#a?b", "http://h/#a?b#c", "x?y", "?", "#?a",
    "#", "#a?b", "a#?b", "ab#?b", "a#b?c", "http://h#?a", "http://h/#?a", "http:#?a", "http:#a?b", "x#a?b#c?d", "x?b?c#d#e", "x?a#b?c", "##?a", "a##?b", "#a#b?c", "#a?b#c",
    " #?a", "/#?a", "://#?a", "ftp:#?a", "file:#?a", "file://h/#?a#b", "res://h/#?a#b", "?#a", "?#?a", "x?#?a", "??#",
    "res:#?a", "zz:#?a", "http://#?a", "http:/#?a", "file://#?a", "zz://#?a", "file:##?a", "zz:a#?b", "http:a#?b",
};
static const DWORD LENGTHS[] = {30, 31, 32, 33, 62, 63, 64, 65, 126, 127, 128, 129, 254, 255, 256, 257, 258, 259, 260, 261, 262, 2047, 2048, 2075, 2076, 2077,
                                2078, 2079, 2080, 2081, 2082, 2083, 2084, 2085, 2100, 4095, 4096, 4097, 5000};
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static TCH url[SIZE];
static TCH buffer[SIZE];
static char texts[2][256];
static DWORD text_len;

static void add(DWORD row, char c) {
    if (text_len < sizeof(texts[0]) - 1u) {
        texts[row][text_len] = c;
        text_len++;
        texts[row][text_len] = 0;
    }
}

static char digit(DWORD value) {
    return (char)(value < 10u ? '0' + value : 'A' + value - 10u);
}

static void add_number(DWORD row, DWORD value, DWORD base) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = digit(value % base);
        value /= base;
    } while (value != 0);
    while (digits[at] != 0) {
        add(row, digits[at]);
        at++;
    }
}

/* 入れた文字は unit、二つ目のバイトがあれば second (無ければ 0)。二つなら `*` は二つの並び */
static void add_answer(DWORD row, LONG answer, DWORD size, TCH unit, TCH second) {
    const TCH *at = buffer;
    DWORD error = GetLastError();
    add_number(row, (DWORD)answer, 16);
    add(row, ',');
    if (answer == 0 || answer == 1) {
        if (answer == 0 || size < SIZE) {
            add_number(row, size, 10);
            add(row, ',');
        }
        while (*at != 0) {
            DWORD width = second != 0 ? 2u : 1u;
            if (unit != 0 && at[0] == unit && (second == 0 || at[1] == second)) {
                add(row, '*');
                at += width;
            } else if (unit != 0 && second == 0 && (DWORD)unit < 0x100u && at[0] == '%' && at[1] == (TCH)digit(unit >> 4) && at[2] == (TCH)digit(unit & 15u)) {
                add(row, '%');
                add(row, '*');
                at += 3;
            } else {
                if (*at >= ' ' && *at < 0x7Fu) {
                    add(row, (char)*at);
                } else {
                    add(row, '{');
                    add_number(row, *at, 16);
                    add(row, '}');
                }
                at++;
            }
        }
    }
    if (error != MARK) {
        add(row, '!');
        add_number(row, error, 10);
    }
}

static void ask(DWORD row, DWORD which, TCH unit, TCH second) {
    DWORD size = SIZE;
    LONG answer;
    buffer[0] = 0;
    text_len = 0;
    SetLastError(MARK);
    answer = which >= APPLY ? UG(UrlApplyScheme)(url, buffer, &size, which - APPLY) : UG(UrlGetPart)(url, buffer, &size, which, 0);
    add_answer(row, answer, size, unit, second);
}

static BOOL same_text(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

/* `@` は入れる文字、`@@` は `@` そのもの */
static void fill(const char *pattern, TCH unit, TCH second) {
    DWORD at = 0;
    while (*pattern != 0) {
        if (pattern[0] == '@' && pattern[1] == '@') {
            url[at] = '@';
            pattern++;
        } else if (*pattern == '@') {
            url[at] = unit;
            if (second != 0) {
                at++;
                url[at] = second;
            }
        } else {
            url[at] = (TCH)(unsigned char)*pattern;
        }
        at++;
        pattern++;
    }
    url[at] = 0;
}

static void run(const Shape *shape, const char *mark, DWORD from, DWORD to, DWORD row) {
    put(shape->name);
    put(mark);
    put(" ");
    put_hex(from);
    put("-");
    put_hex(to);
    put("=");
    put(texts[row]);
    put("\r\n");
}

static void sweep(const Shape *shape, TCH lead) {
    const char *mark = lead != 0 ? "-pair" : "";
    DWORD from = 1;
    DWORD row = 0;
    DWORD unit;
    for (unit = 1; unit <= LAST; unit++) {
        TCH first = lead != 0 ? lead : (TCH)unit;
        TCH second = lead != 0 ? (TCH)unit : 0;
        fill(shape->pattern, first, second);
        ask(1u - row, shape->ask, first, second);
        if (unit == 1u) {
            row = 1u - row;
        } else if (!same_text(texts[0], texts[1])) {
            run(shape, mark, from, unit - 1u, row);
            from = unit;
            row = 1u - row;
        }
    }
    run(shape, mark, from, LAST, row);
}

static void file(const char *path) {
    DWORD i;
    for (i = 0; path[i] != 0; i++) {
        url[i] = (TCH)(unsigned char)path[i];
    }
    url[i] = 0;
    ask(0, APPLY + 4u, 0, 0);
    put("file ");
    put(path);
    put("=");
    put(texts[0]);
    put("\r\n");
}

/* URL の部分 1 から 6 */
static void parts(const char *name, const char *text, const char *tail) {
    DWORD at = 0;
    DWORD part;
    while (*text != 0) {
        url[at] = (TCH)(unsigned char)*text;
        at++;
        text++;
    }
    while (*tail != 0) {
        url[at] = (TCH)(unsigned char)*tail;
        at++;
        tail++;
    }
    url[at] = 0;
    text_len = 0;
    for (part = 0; part < at; part++) {
        add(0, (char)url[part]);
    }
    put(name);
    put(texts[0]);
    for (part = 1; part <= 6; part++) {
        ask(0, part, 0, 0);
        put(" ");
        put(texts[0]);
    }
    put("\r\n");
}

static void files(const char *prefix, DWORD longest) {
    char path[8];
    DWORD len;
    DWORD total = 1;
    path[0] = prefix[0];
    path[1] = prefix[1];
    for (len = 0; len <= longest; len++) {
        DWORD index;
        for (index = 0; index < total; index++) {
            DWORD rest = index;
            DWORD i;
            for (i = 0; i < len; i++) {
                path[2u + len - 1u - i] = ALPHABET[rest % 8u];
                rest /= 8u;
            }
            path[2u + len] = 0;
            file(path);
        }
        total *= 8u;
    }
}

/* 頭の後に `a` を足して長さ len にした URL */
static void stretch(const char *head, DWORD len, const char *name, DWORD which) {
    DWORD i;
    DWORD size = SIZE;
    DWORD used = 0;
    LONG answer;
    for (i = 0; i < len; i++) {
        url[i] = (TCH)(*head != 0 ? (unsigned char)*head : 'a');
        head += *head != 0;
    }
    url[len] = 0;
    buffer[0] = 0;
    SetLastError(MARK);
    answer = which >= APPLY ? UG(UrlApplyScheme)(url, buffer, &size, which - APPLY) : UG(UrlGetPart)(url, buffer, &size, which, 0);
    text_len = 0;
    add_number(0, (DWORD)answer, 16);
    add(0, ',');
    add_number(0, size, 10);
    add(0, ',');
    while (buffer[used] != 0) {
        used++;
    }
    add_number(0, used, 10);
    if (GetLastError() != MARK) {
        add(0, '!');
        add_number(0, GetLastError(), 10);
    }
    put(" ");
    put(name);
    put(":");
    put(texts[0]);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("urlchars: start\r\n");
    for (i = 0; i < COUNT(SHAPES); i++) {
        sweep(&SHAPES[i], 0);
#if !UG_WIDE
        sweep(&SHAPES[i], 0x83);
#endif
    }
    for (i = 0; i < COUNT(PATHS); i++) {
        file(PATHS[i]);
    }
    for (i = 0; i < COUNT(NAMES); i++) {
        parts("name ", NAMES[i], "://u:p@h:9/x?y#z");
        parts("name ", NAMES[i], ":x?y#z");
    }
    for (i = 0; i < COUNT(HOSTS); i++) {
        parts("host ", HOSTS[i], "");
    }
    files("c:", 4);
    files("\\\\", 3);
    for (i = 0; i < COUNT(LENGTHS); i++) {
        text_len = 0;
        add_number(0, LENGTHS[i], 10);
        put("long ");
        put(texts[0]);
        stretch("", LENGTHS[i], "default", APPLY + 1u);
        stretch("www.", LENGTHS[i], "guess", APPLY + 2u);
        stretch("c:\\", LENGTHS[i], "file", APPLY + 4u);
        stretch("c:\\#?", LENGTHS[i], "escape", APPLY + 4u);
        stretch("", LENGTHS[i], "plain", 1);
        stretch("http://", LENGTHS[i], "host", 2);
        stretch("http://h?", LENGTHS[i], "query", 6);
        put("\r\n");
    }
    put("urlchars: end\r\n");
    ExitProcess(42);
}

#endif
