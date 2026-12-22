/*
 * dnsapi の名前の比べ方 (DnsNameCompare_A・W) と確かめ方 (DnsValidateName_W)。
 *
 * - fold<A|W>.<字>: 一字の名前と等しい、他の一字の名前。A は 0x01 から 0x7F の全ての組、W は 0x01 から 0x4FF の字と、その大文字・小文字
 *   (CharUpperW・CharLowerW)。等しい相手の無い字は書かない。
 * - pair.<名前>: 字 `a` `A` `b` `.` の長さ 0 から 3 の全ての名前 (短い順) と A で比べた答えの並び。W の答えが違えばその所を `*` にする。
 * - null.*: NULL の名前。
 * - valid.<名前>: 7 つの書式の答えの並び。字 `a` `1` `.` `-` `_` `*` の長さ 0 から 4 の全ての名前 (`*` は、続くと CI のログの伏せ字と見分けられないので `s` と書く)。
 * - unit.<字>: `a<字>b` の答え。0x01 から 0x17F の字。長さは続く同じ答えの字をまとめて `<初め>-<終わり>` と書く。
 * - long.*: 長い名札と長い名前。
 * 答えの字: 0 は `.`、ERROR_INVALID_NAME は `N`、DNS_ERROR_INVALID_NAME_CHAR は `C`、DNS_ERROR_NUMERIC_NAME は `D`、
 * DNS_ERROR_NON_RFC_NAME は `R`、他は `(<値>)`。
 */
#include "row.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI DnsNameCompare_A(const char *left, const char *right);
IMPORT BOOL WINAPI DnsNameCompare_W(const WCHAR *left, const WCHAR *right);
IMPORT long WINAPI DnsValidateName_W(const WCHAR *name, DWORD format);
IMPORT WCHAR *WINAPI CharUpperW(WCHAR *unit);
IMPORT WCHAR *WINAPI CharLowerW(WCHAR *unit);

#define FORMATS 7

static const char NAMES[] = "aAb.";
static const char UNITS[] = "a1.-_*";

static WCHAR text[600];

/* `at` 番目の (短い順の) 名前を units の字で作る。長さを返す。 */
static int nth(DWORD at, const char *units, DWORD count, char *name) {
    DWORD size = 1;
    int length = 0, place;
    while (at >= size) {
        at -= size;
        size *= count;
        length++;
    }
    for (place = length - 1; place >= 0; place--) {
        name[place] = units[at % count];
        at /= count;
    }
    name[length] = 0;
    return length;
}

static void widen(const char *name, WCHAR *wide) {
    do {
        *wide++ = (unsigned char)*name;
    } while (*name++ != 0);
}

static void add_status(long status) {
    switch (status) {
    case 0: add('.'); break;
    case 123: add('N'); break;
    case 9560: add('C'); break;
    case 9561: add('D'); break;
    case 9556: add('R'); break;
    default: add('('); add_number((DWORD)status); add(')'); break;
    }
}

static void add_statuses(const WCHAR *name) {
    DWORD format;
    for (format = 0; format < FORMATS; format++) {
        add_status(DnsValidateName_W(name, format));
    }
}

static void validate(const char *label, const WCHAR *name) {
    add_text(label);
    add('=');
    SetLastError(MARK);
    add_statuses(name);
    add_error(GetLastError());
    finish();
}

/* 名札の長さ `label` の `a` を `count` 個、`.` でつなぐ。終わりに `extra` の `a`、end なら `.`。 */
static void lengthy(DWORD label, DWORD count, DWORD extra, BOOL end) {
    DWORD at, unit, filled_units = 0;
    for (at = 0; at < count; at++) {
        for (unit = 0; unit < label; unit++) {
            text[filled_units++] = 'a';
        }
        if (at + 1 < count || extra != 0) {
            text[filled_units++] = '.';
        }
    }
    for (unit = 0; unit < extra; unit++) {
        text[filled_units++] = 'a';
    }
    if (end) {
        text[filled_units++] = '.';
    }
    text[filled_units] = 0;
    add_text("long.");
    add_number(label);
    add('.');
    add_number(count);
    add('.');
    add_number(extra);
    add_text(end ? ".e=" : "=");
    add_statuses(text);
    finish();
}

static void folds(void) {
    DWORD left, right;
    char a[2] = {0, 0}, b[2] = {0, 0};
    WCHAR w[2] = {0, 0}, v[2] = {0, 0};
    for (left = 1; left < 0x80; left++) {
        BOOL any = FALSE;
        a[0] = (char)left;
        for (right = 1; right < 0x80; right++) {
            b[0] = (char)right;
            if (left != right && DnsNameCompare_A(a, b)) {
                if (!any) {
                    add_text("foldA.");
                    add_hex(left, 2);
                    add('=');
                    any = TRUE;
                } else {
                    add(' ');
                }
                add_hex(right, 2);
            }
        }
        if (any) {
            finish();
        }
    }
    for (left = 1; left < 0x500; left++) {
        WCHAR others[3];
        int at;
        BOOL any = FALSE;
        w[0] = (WCHAR)left;
        others[0] = (WCHAR)(DWORD)CharUpperW((WCHAR *)left);
        others[1] = (WCHAR)(DWORD)CharLowerW((WCHAR *)left);
        for (at = 0; at < 2; at++) {
            v[0] = others[at];
            if (v[0] != w[0] && DnsNameCompare_W(w, v)) {
                add_text(any ? " " : "foldW.");
                if (!any) {
                    add_hex(left, 3);
                    add('=');
                }
                any = TRUE;
                add_hex(v[0], 3);
            }
        }
        if (any) {
            finish();
        }
    }
}

static void pairs(void) {
    DWORD left, right;
    char a[4], b[4];
    WCHAR w[4], v[4];
    for (left = 0; left < 85; left++) {
        nth(left, NAMES, 4, a);
        widen(a, w);
        add_text("pair.");
        add_text(a);
        add('=');
        for (right = 0; right < 85; right++) {
            BOOL narrow;
            nth(right, NAMES, 4, b);
            widen(b, v);
            narrow = DnsNameCompare_A(a, b);
            add(narrow == DnsNameCompare_W(w, v) ? (char)('0' + narrow) : '*');
        }
        finish();
    }
    add_text("null.A=");
    add_number((DWORD)DnsNameCompare_A(NULL, NULL));
    add_number((DWORD)DnsNameCompare_A(NULL, ""));
    add_number((DWORD)DnsNameCompare_A("", NULL));
    add_number((DWORD)DnsNameCompare_A("a", NULL));
    add_text(" W=");
    w[0] = 0;
    v[0] = 'a';
    v[1] = 0;
    add_number((DWORD)DnsNameCompare_W(NULL, NULL));
    add_number((DWORD)DnsNameCompare_W(NULL, w));
    add_number((DWORD)DnsNameCompare_W(w, NULL));
    add_number((DWORD)DnsNameCompare_W(v, NULL));
    finish();
}

static void units(void) {
    DWORD unit, first = 1, format;
    long last[FORMATS], now[FORMATS];
    WCHAR name[4] = {'a', 0, 'b', 0};
    for (unit = 1; unit <= 0x180; unit++) {
        BOOL same = TRUE;
        for (format = 0; format < FORMATS; format++) {
            name[1] = (WCHAR)unit;
            now[format] = unit == 0x180 ? -1 : DnsValidateName_W(name, format);
            same = same && now[format] == last[format];
        }
        if (unit > 1 && !same) {
            add_text("unit.");
            add_hex(first, 3);
            add('-');
            add_hex(unit - 1, 3);
            add('=');
            for (format = 0; format < FORMATS; format++) {
                add_status(last[format]);
            }
            finish();
            first = unit;
        }
        for (format = 0; format < FORMATS; format++) {
            last[format] = now[format];
        }
    }
}

void entry(void) {
    DWORD at, size;
    char name[8];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dnsname: start\r\n");
    folds();
    pairs();
    for (at = 0; at < 1555; at++) {
        nth(at, UNITS, 6, name);
        widen(name, text);
        add_text("valid.");
        for (size = 0; name[size] != 0; size++) {
            add(name[size] == '*' ? 's' : name[size]);
        }
        add('=');
        add_statuses(text);
        finish();
    }
    units();
    for (size = 62; size < 67; size++) {
        lengthy(size, 1, 0, FALSE);
        lengthy(size, 1, 0, TRUE);
        lengthy(size, 1, 1, FALSE);
    }
    for (size = 58; size < 64; size++) {
        lengthy(63, 3, size, FALSE);
        lengthy(63, 3, size, TRUE);
    }
    lengthy(63, 4, 1, FALSE);
    lengthy(1, 127, 0, FALSE);
    lengthy(1, 127, 0, TRUE);
    lengthy(1, 128, 0, FALSE);
    lengthy(1, 128, 0, TRUE);
    lengthy(1, 129, 0, FALSE);
    for (at = 0; at < 8; at++) {
        static const char *const CHOSEN[8] = {"localhost", "a.b.example.com", "192.168.0.1", "1a.b", "_sip._tcp.example.com", "*.example.com", "a b.c", "-a.b-"};
        widen(CHOSEN[at], text);
        add_text("name.");
        validate(CHOSEN[at], text);
    }
    put("dnsname: end\r\n");
    ExitProcess(42);
}
