/*
 * dnsapi の名前の確かめ方の、長い名前と ASCII でない字 (書き方は guest/dnsname.c)。
 *
 * - srv.<初め>.<残りの長さ>: SRV の書式 (5) の答え。字 `a` `_` `.` の <初め> に、長さ 4 までの全ての残りを続けた名前。初めは長さ 1 から 3。
 * - far.<字>-<字>: 一字の名前の、名前の書式 (0) の答え。0x180 から 0xFFFF の字を、続く同じ答えでまとめる。
 * - many.<字>.<数>: 同じ字だけの名札の答え (長さを数える単位)。bad.*: 長すぎる名札と、使えない字の両方を持つ名前。
 * - error.*: 答えと、変わった最後のエラー。
 */
#include "row.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI DnsNameCompare_A(const char *left, const char *right);
IMPORT BOOL WINAPI DnsNameCompare_W(const WCHAR *left, const WCHAR *right);
IMPORT long WINAPI DnsValidateName_W(const WCHAR *name, DWORD format);
IMPORT WCHAR *WINAPI CharUpperW(WCHAR *unit);
IMPORT WCHAR *WINAPI CharLowerW(WCHAR *unit);

#define FORMATS 7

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


static void service(void) {
    static const char LETTERS[] = "a_.";
    DWORD start, rest;
    for (start = 1; start < 40; start++) {
        char name[12];
        int length = nth(start, LETTERS, 3, name);
        add_text("srv.");
        add_text(name);
        add('=');
        for (rest = 0; rest < 121; rest++) {
            nth(rest, LETTERS, 3, name + length);
            widen(name, text);
            add_status(DnsValidateName_W(text, 5));
        }
        finish();
    }
}

static void far_units(void) {
    DWORD unit, first = 0x180;
    long last = 0;
    WCHAR name[3] = {0, 0, 0};
    for (unit = 0x180; unit <= 0x10000; unit++) {
        long now = -1;
        if (unit < 0x10000) {
            name[0] = (WCHAR)unit;
            now = DnsValidateName_W(name, 0);
        }
        if (unit > 0x180 && now != last) {
            add_text("far.");
            add_hex(first, 4);
            add('-');
            add_hex(unit - 1, 4);
            add('=');
            add_status(last);
            finish();
            first = unit;
        }
        last = now;
    }
}

static void many(DWORD unit, DWORD count, BOOL star) {
    DWORD at;
    for (at = 0; at < count; at++) {
        text[at] = (WCHAR)unit;
    }
    text[count] = star ? '*' : 0;
    text[count + 1] = 0;
    add_text(star ? "bad." : "many.");
    add_number(unit);
    add('.');
    add_number(count);
    add('=');
    add_statuses(text);
    finish();
}

void entry(void) {
    static const DWORD COUNTS[] = {0x14, 0x15, 0x16, 0x1F, 0x20, 0x3F, 0x40};
    static const WCHAR UNITS[] = {0xE9, 0x3042, 0xD83D};
    static const char *const CHOSEN[] = {"ok", "a.b", "a*", "a_", "a..b", "1.1"};
    DWORD at, unit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dnsmore: start\r\n");
    service();
    far_units();
    for (unit = 0; unit < 3; unit++) {
        for (at = 0; at < sizeof(COUNTS) / sizeof(COUNTS[0]); at++) {
            many(UNITS[unit], COUNTS[at], FALSE);
        }
    }
    for (at = 0x54; at < 0x100; at += 0x55) {
        many(0x3042, at, FALSE);
        many('a', at, TRUE);
    }
    many('a', 0x3F, TRUE);
    many('a', 0x3E, TRUE);
    many('a', 0xFF, TRUE);
    many('*', 0x40, FALSE);
    many('_', 0x40, FALSE);
    for (at = 0; at < sizeof(CHOSEN) / sizeof(CHOSEN[0]); at++) {
        long got;
        DWORD error;
        widen(CHOSEN[at], text);
        add_text("error.");
        add_text(CHOSEN[at]);
        add('=');
        SetLastError(MARK);
        got = DnsValidateName_W(text, at == 5 ? 6 : 0);
        error = GetLastError();
        add_status(got);
        add_error(error);
        finish();
    }
    put("dnsmore: end\r\n");
    ExitProcess(42);
}
