/*
 * DirectWrite の受けるロケールの名前の測定: CreateTextFormat と CreateNumberSubstitution が、短い名前の全て・区切りの長さの
 * 組・一文字ずつの差し替えを受けるか (受けたものの印を 32 個ずつの語で書く) と、受けた名前の写し (小文字にしたもの)。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);

static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR ALPHABET[6] = {'a', '1', '-', '_', ' ', '.'};

static void *factory;
static WCHAR name[200];
static DWORD length_of;

/* 印の並び。0 から 4 は CreateNumberSubstitution の方法、5 は CreateTextFormat。 */
#define KINDS 6
static DWORD bits[KINDS];
static DWORD filled;
static DWORD row;
static DWORD unlike;

static void flush(void) {
    DWORD i;
    if (filled == 0) {
        return;
    }
    put_hex(row);
    for (i = 0; i < KINDS; i++) {
        put(" ");
        put_hex(bits[i]);
        bits[i] = 0;
    }
    put("\r\n");
    filled = 0;
    row++;
}

static void begin(const char *title) {
    flush();
    row = 0;
    put(title);
    put("\r\n");
}

static void push(WCHAR unit) {
    name[length_of] = unit;
    length_of++;
    name[length_of] = 0;
}

static void check(void) {
    void *got;
    DWORD i;
    for (i = 0; i < 5; i++) {
        if (SLOT(factory, 22, SUBSTITUTE)(factory, i, name, 0, &got) == 0) {
            bits[i] |= 1u << filled;
            release(got);
        }
    }
    if (SLOT(factory, 15, CREATEFORMAT)(factory, ARIAL, NULL, 400, 0, 5, 0x41800000u, name, &got) == 0) {
        WCHAR copy[200];
        bits[5] |= 1u << filled;
        if (SLOT(got, 26, GETFN)(got) != length_of) {
            unlike++;
        }
        SLOT(got, 27, NAMEFN)(got, copy, COUNT(copy));
        for (i = 0; i <= length_of; i++) {
            WCHAR small = name[i] >= 'A' && name[i] <= 'Z' ? (WCHAR)(name[i] + 32) : name[i];
            if (copy[i] != small) {
                unlike++;
                break;
            }
        }
        release(got);
    }
    filled++;
    if (filled == 32) {
        flush();
    }
}

static void run(WCHAR unit, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        push(unit);
    }
}

/* 長さ 0 から 4 の、六つの文字の全ての並び。 */
static void short_names(void) {
    DWORD length;
    DWORD total = 1;
    DWORD n;
    begin("short");
    for (length = 0; length <= 4; length++) {
        for (n = 0; n < total; n++) {
            DWORD rest = n;
            DWORD i;
            length_of = 0;
            name[0] = 0;
            for (i = 0; i < length; i++) {
                push(ALPHABET[rest % 6]);
                rest /= 6;
            }
            check();
        }
        total *= 6;
    }
}

/* 区切り `-` か `_` で結んだ三つの部分の長さの組。 */
static void parts(const char *title, WCHAR first, WCHAR second, WCHAR third, WCHAR joint) {
    DWORD a;
    DWORD b;
    DWORD c;
    begin(title);
    for (a = 1; a <= 9; a++) {
        for (b = 0; b <= 9; b++) {
            for (c = 0; c <= 9; c++) {
                length_of = 0;
                run(first, a);
                if (b != 0) {
                    push(joint);
                    run(second, b);
                }
                if (c != 0) {
                    push(joint);
                    run(third, c);
                }
                check();
            }
        }
    }
}

/* 二つ目の文字を一つずつ差し替えた `a?`、続けて `aa-??` の四つ目。 */
static void units(void) {
    DWORD unit;
    begin("units first");
    for (unit = 0; unit < 0x300; unit++) {
        length_of = 0;
        push('a');
        push((WCHAR)unit);
        if (unit == 0) {
            length_of = 1;
        }
        check();
    }
    begin("units region");
    for (unit = 1; unit < 0x300; unit++) {
        length_of = 0;
        run('a', 2);
        push('-');
        push('a');
        push((WCHAR)unit);
        check();
    }
    begin("units wide");
    for (unit = 0x300; unit < 0x10000; unit += 0x55) {
        length_of = 0;
        push('a');
        push((WCHAR)unit);
        check();
    }
}

/* 長い名前: 長さ n を八文字までの部分に分けたもの。 */
static void long_names(void) {
    DWORD size;
    DWORD n;
    for (size = 2; size <= 8; size += 3) {
        begin("long");
        for (n = 1; n <= 100; n++) {
            length_of = 0;
            while (length_of < n) {
                push(length_of % (size + 1) == size ? '-' : 'a');
            }
            check();
        }
    }
}

static void error_of(const char *text, DWORD method) {
    void *got = (void *)MARK;
    HRESULT hr;
    length_of = 0;
    name[0] = 0;
    while (*text != 0) {
        push((unsigned char)*text);
        text++;
    }
    SetLastError(MARK);
    hr = SLOT(factory, 22, SUBSTITUTE)(factory, method, name, 0, &got);
    made(" error", hr, got);
}

void entry(void) {
    static const char *const BAD[] = {"x", "not a locale", "x", "a b", "aaaaaaaaa", "aa-aaaaaaaaa", "aa-", "-aa", "1", "11", "aa.aa", "not a locale"};
    DWORD i;
    DWORD method;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwlocale: start\r\n");
    line("factory", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    for (method = 0; method < 5; method++) {
        line("method", method);
        for (i = 0; i < COUNT(BAD); i++) {
            put(BAD[i]);
            error_of(BAD[i], method);
        }
    }
    short_names();
    parts("letters", 'a', 'b', 'c', '-');
    parts("upper", 'A', 'B', 'C', '-');
    parts("low", 'a', 'b', 'c', '_');
    parts("digits second", 'a', '1', 'c', '-');
    parts("digits third", 'a', 'b', '1', '-');
    parts("digits both", 'a', '1', '1', '-');
    parts("private", 'x', 'b', 'c', '-');
    parts("extension", 'd', 'x', 'c', '-');
    units();
    long_names();
    flush();
    line("unlike", unlike);
    put("dwlocale: done\r\n");
    ExitProcess(42);
}
