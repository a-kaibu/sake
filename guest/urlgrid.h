/*
 * shlwapi の URL の関数 (UrlGetPart・UrlApplyScheme) の格子 (guest/urlgrid.c は A、guest/urlgridw.c は W)。`UG_WIDE` を 0 か 1 に
 * してから読む。
 *
 * スキーム・区切り・宛先・続きの組の全てと手で選んだ URL について、一行 `u<番号>=<URL> <欄>` を書く。UrlGetPart の欄は部分
 * (SCHEME 1 から QUERY 6) ごとに `g<部分>:<結果>`、結果が違うときだけ URL_PARTFLAG_KEEPSCHEME の `k<部分>:<結果>`。
 * UrlApplyScheme の欄は旗 0 から 15 の答えを同じものどうしまとめて `a<旗>,<旗>:<結果>`。
 *
 * 結果は `<HRESULT の印><長さ>,<文字列>`: 印は `S` (S_OK)・`F` (S_FALSE)・`I` (E_INVALIDARG)・`E` (E_FAIL)・`P` (E_POINTER)、他は 16 進。
 * 長さは長さの引数の後の値、文字列はバッファ (書かれなければ `=`)。
 *
 * 続けて、バッファの長さを 0 から 12 まで変えた答え (`size` の行) と、NULL の引数の答え (`null` の行) を書く。どの呼び出しも前に
 * 最後のエラーを 1234 にし、変わっていれば行の終わりに `!<16 進>` を書く。
 */
#ifndef SAKE_GUEST_URLGRID_H
#define SAKE_GUEST_URLGRID_H

#include "out.h"

#if UG_WIDE
typedef unsigned short TCH;
#define UG(name) name##W
#else
typedef unsigned char TCH;
#define UG(name) name##A
#endif

IMPORT LONG WINAPI UG(UrlGetPart)(const TCH *url, TCH *part, DWORD *size, DWORD which, DWORD flags);
IMPORT LONG WINAPI UG(UrlApplyScheme)(const TCH *url, TCH *applied, DWORD *size, DWORD flags);

#define MARK 1234u
#define SIZE 200u

static const char *const SCHEMES[] = {"", "http", "FILE", "ftp", "x", "a1+-.", "1ab", "mailto"};
static const char *const JOINS[] = {"", ":", "://", ":\\\\"};
static const char *const HOSTS[] = {"", "h", "u@h:80", "u:p@h", "c:", ":@:"};
static const char *const TAILS[] = {"", "/a?q#f", "?q", "\\b#f?q"};
static const char *const EXTRA[] = {
    "www.a.com", "WWW.a.com", "www", "www.", "wwwa.com", "ftp.a.com", "ftp", "home.a", "mosaic.a", "gopher.a", "c:\\a\\b", "c:/a", "c:", "c",
    "\\\\srv\\share\\a", "\\\\", "\\a", "/a/b", "//h/a", "a b", " http://h", "http ://h", "http:/h/a", "http:h", "https://u:p:q@h:1:2/x", "http://a@b@c/",
    "http://[::1]:80/a", "file:///c:/a", "file://srv/a?q", "file:c:\\a", "news:a.b", "nntp://h", "gopher://h", "telnet://u@h:23", "snews://h",
    "res://a.dll/b", "about:blank", "javascript:a?b", "local://h", "shell:a", "ab:c", "a:b", "http://h/?a?b#c?d", "http://h/a#b/c?d", "http:?q", "wais://h",
    "mk://h", "ms-its:a", "zz://u:p@h:9/x?y#z", "https:", "http:/", "http://", "http:///", "http:////h", "localhost", "127.0.0.1", "a.b.c/d",
};
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static TCH url[SIZE];
static TCH buffer[SIZE];
static char row_text[8192];
static DWORD row_len;

static void add(char c) {
    row_text[row_len] = c;
    row_len++;
}

static void add_text(const char *s) {
    while (*s != 0) {
        add(*s);
        s++;
    }
}

static void add_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    add_text(digits + at);
}

static void add_units(const TCH *units) {
    while (*units != 0) {
        add(*units == ' ' ? '_' : *units < 0x7Fu ? (char)*units : '%');
        units++;
    }
}

static void flush(void) {
    DWORD written = 0;
    add_text("\r\n");
    WriteFile(out, row_text, row_len, &written, NULL);
    row_len = 0;
}

static void add_error(void) {
    DWORD error = GetLastError();
    if (error != MARK) {
        add('!');
        add_dec(error);
    }
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < SIZE; i++) {
        buffer[i] = 'x';
    }
    SetLastError(MARK);
}

static void result(LONG answer, DWORD size) {
    switch ((DWORD)answer) {
    case 0: add('S'); break;
    case 1: add('F'); break;
    case 0x80070057u: add('I'); break;
    case 0x80004005u: add('E'); break;
    case 0x80004003u: add('P'); break;
    default:
        add('?');
        add_dec((DWORD)answer);
        break;
    }
    add_dec(size);
    add(',');
    if (buffer[0] == 'x' && buffer[1] == 'x' && buffer[2] == 'x') {
        add('=');
    } else {
        buffer[SIZE - 1u] = 0;
        add_units(buffer);
    }
    add_error();
}

static BOOL same_text(const char *a, DWORD a_len, const char *b, DWORD b_len) {
    DWORD i;
    if (a_len != b_len) {
        return FALSE;
    }
    for (i = 0; i < a_len; i++) {
        if (a[i] != b[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static void row(DWORD index) {
    static char results[16][256];
    static DWORD lengths[16];
    BOOL done[16];
    DWORD part;
    DWORD flags;
    DWORD k;
    add('u');
    add_dec(index);
    add('=');
    add_units(url);
    for (part = 1; part <= 6; part++) {
        DWORD size = SIZE;
        DWORD from;
        DWORD mid;
        LONG answer;
        clear();
        answer = UG(UrlGetPart)(url, buffer, &size, part, 0);
        add_text(" g");
        add_dec(part);
        add(':');
        from = row_len;
        result(answer, size);
        mid = row_len;
        size = SIZE;
        clear();
        answer = UG(UrlGetPart)(url, buffer, &size, part, 1);
        add_text(" k");
        add_dec(part);
        add(':');
        k = row_len;
        result(answer, size);
        if (same_text(row_text + from, mid - from, row_text + k, row_len - k)) {
            row_len = mid;
        }
    }
    for (flags = 0; flags < 16u; flags++) {
        DWORD size = SIZE;
        DWORD from = row_len;
        LONG answer;
        clear();
        answer = UG(UrlApplyScheme)(url, buffer, &size, flags);
        result(answer, size);
        lengths[flags] = row_len - from;
        for (k = 0; k < lengths[flags]; k++) {
            results[flags][k] = row_text[from + k];
        }
        row_len = from;
        done[flags] = FALSE;
    }
    for (flags = 0; flags < 16u; flags++) {
        if (done[flags]) {
            continue;
        }
        add_text(" a");
        add_dec(flags);
        for (k = flags + 1u; k < 16u; k++) {
            if (same_text(results[flags], lengths[flags], results[k], lengths[k])) {
                add(',');
                add_dec(k);
                done[k] = TRUE;
            }
        }
        add(':');
        for (k = 0; k < lengths[flags]; k++) {
            add(results[flags][k]);
        }
    }
    flush();
}

static DWORD join(DWORD at, const char *s) {
    while (*s != 0) {
        url[at] = (TCH)(unsigned char)*s;
        at++;
        s++;
    }
    url[at] = 0;
    return at;
}

void entry(void) {
    DWORD index;
    DWORD total = COUNT(SCHEMES) * COUNT(JOINS) * COUNT(HOSTS) * COUNT(TAILS);
    DWORD size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("urlgrid: start\r\n");
    for (index = 0; index < total; index++) {
        DWORD rest = index;
        DWORD at = join(0, SCHEMES[rest / (COUNT(JOINS) * COUNT(HOSTS) * COUNT(TAILS))]);
        rest %= COUNT(JOINS) * COUNT(HOSTS) * COUNT(TAILS);
        at = join(at, JOINS[rest / (COUNT(HOSTS) * COUNT(TAILS))]);
        rest %= COUNT(HOSTS) * COUNT(TAILS);
        at = join(at, HOSTS[rest / COUNT(TAILS)]);
        join(at, TAILS[rest % COUNT(TAILS)]);
        row(index);
    }
    for (index = 0; index < COUNT(EXTRA); index++) {
        join(0, EXTRA[index]);
        row(total + index);
    }
    for (size = 0; size <= 12u; size++) {
        DWORD left = size;
        LONG answer;
        add_text("size");
        add_dec(size);
        join(0, "http://host/");
        clear();
        answer = UG(UrlGetPart)(url, buffer, &left, 2, 0);
        add(' ');
        result(answer, left);
        left = size;
        join(0, "host");
        clear();
        answer = UG(UrlApplyScheme)(url, buffer, &left, 1);
        add(' ');
        result(answer, left);
        left = size;
        join(0, "http://");
        clear();
        answer = UG(UrlGetPart)(url, buffer, &left, 2, 0);
        add(' ');
        result(answer, left);
        flush();
    }
    for (index = 0; index < 8u; index++) {
        DWORD left = SIZE;
        LONG answer;
        join(0, "http://host/");
        add_text("null");
        add_dec(index);
        clear();
        answer = UG(UrlGetPart)(index & 1u ? NULL : url, index & 2u ? NULL : buffer, index & 4u ? NULL : &left, 2, 0);
        add(' ');
        result(answer, left);
        left = SIZE;
        join(0, "host");
        clear();
        answer = UG(UrlApplyScheme)(index & 1u ? NULL : url, index & 2u ? NULL : buffer, index & 4u ? NULL : &left, 1);
        add(' ');
        result(answer, left);
        flush();
    }
    for (index = 0; index < 10u; index++) {
        DWORD left = SIZE;
        LONG answer;
        join(0, "http://u:p@host:1/?q");
        add_text("part");
        add_dec(index);
        clear();
        answer = UG(UrlGetPart)(url, buffer, &left, index, 0);
        add(' ');
        result(answer, left);
        left = SIZE;
        clear();
        answer = UG(UrlGetPart)(url, buffer, &left, 2, 1u << index);
        add(' ');
        result(answer, left);
        flush();
    }
    put("urlgrid: end\r\n");
    ExitProcess(42);
}

#endif
