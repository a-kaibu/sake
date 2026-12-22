/*
 * DirectWrite の受けるロケールの名前の測定: CreateTextFormat と CreateNumberSubstitution が、短い名前の全て・区切りの長さの
 * 組・一文字ずつの差し替えを受けるか (受けたものの印を 32 個ずつの語で書く) と、受けた名前の写し (小文字にしたもの)。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);

IMPORT DWORD WINAPI EnumSystemLocalesEx(void *proc, DWORD flags, DWORD param, void *reserved);

static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR ALPHABET[6] = {'a', '1', '-', '_', ' ', '.'};

static void *factory;
static WCHAR name[200];
static DWORD length_of;

/* 印の並び: 方法 0 の置き換えを作れたか、最後のエラーを変えたか、方法 1 の同じ二つ、CreateTextFormat で作れたか。 */
#define KINDS 5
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
    for (i = 0; i < 2; i++) {
        SetLastError(MARK);
        if (SLOT(factory, 22, SUBSTITUTE)(factory, i, name, 0, &got) == 0) {
            bits[2 * i] |= 1u << filled;
            release(got);
        }
        if (GetLastError() != MARK) {
            bits[2 * i + 1] |= 1u << filled;
        }
    }
    if (SLOT(factory, 15, CREATEFORMAT)(factory, ARIAL, NULL, 400, 0, 5, 0x41800000u, name, &got) == 0) {
        WCHAR copy[200];
        bits[4] |= 1u << filled;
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

static const char *const FIRST[] = {"a", "x", "aa", "aaa", "aaaa", "en"};
static const char *const PART[] = {"b", "bb", "bbb", "bbbb", "bbbbb", "bbbbbbbb", "bbbbbbbbb", "1", "11", "111", "1111", "11111", "1bbb", "b1", "bb1", "b111", "x"};
static const char *const SMALL[] = {"b", "bb", "bbb", "bbbb", "bbbbb", "111", "1bbb", "x"};
static const WCHAR JOINTS[2] = {'-', '_'};

static void text(const char *more) {
    while (*more != 0) {
        push((unsigned char)*more);
        more++;
    }
}

/* 名前を length 文字に戻して、区切りと部分を足す。 */
static DWORD extend(DWORD length, DWORD joint, const char *more) {
    length_of = length;
    push(JOINTS[joint]);
    text(more);
    return length_of;
}

/* 区切り `-` か `_` で結んだ二つから四つの部分の組。 */
static void parts(void) {
    DWORD a;
    DWORD i;
    DWORD k;
    DWORD m;
    DWORD first;
    begin("two");
    for (a = 0; a < COUNT(FIRST); a++) {
        length_of = 0;
        text(FIRST[a]);
        first = length_of;
        for (i = 0; i < 2 * COUNT(PART); i++) {
            extend(first, i % 2, PART[i / 2]);
            check();
        }
    }
    begin("three");
    for (a = 0; a < COUNT(FIRST); a++) {
        length_of = 0;
        text(FIRST[a]);
        first = length_of;
        for (i = 0; i < 2 * COUNT(PART); i++) {
            DWORD two = extend(first, i % 2, PART[i / 2]);
            for (k = 0; k < 2 * COUNT(PART); k++) {
                extend(two, k % 2, PART[k / 2]);
                check();
            }
        }
    }
    begin("four");
    length_of = 0;
    text("aa");
    for (i = 0; i < 2 * COUNT(SMALL); i++) {
        DWORD two = extend(2, i % 2, SMALL[i / 2]);
        for (k = 0; k < 2 * COUNT(SMALL); k++) {
            DWORD three = extend(two, k % 2, SMALL[k / 2]);
            for (m = 0; m < 2 * COUNT(SMALL); m++) {
                extend(three, m % 2, SMALL[m / 2]);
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
        text("aa-a");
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

/* 長い名前: 長さ n を、部分の大きさ size ごとに joint で区切ったもの。 */
static void long_names(DWORD size, WCHAR joint) {
    DWORD n;
    begin("long");
    for (n = 1; n <= 180; n++) {
        length_of = 0;
        while (length_of < n) {
            push(length_of % (size + 1) == size ? joint : 'a');
        }
        check();
    }
}

/* 名前を受けたことが、`_` で区切った同じ名前を受けるかに効くか。同じ言語は一つの組だけで使う。 */
static const struct {
    DWORD method;
    const char *name;
} ORDER[] = {
    {0, "qa_bb"}, {0, "qa-bb"}, {0, "qa_bb"}, {0, "QA_bB"},
    {2, "qb-bb"}, {0, "qb_bb"},
    {1, "qc-bb"}, {0, "qc_bb"},
    {0, "qd-bb-bbbbbbbbb"}, {0, "qd_bb"},
    {0, "qe-bb-c-bbbbbbbbb"}, {0, "qe_bb"}, {0, "qe_bb_c"}, {0, "qe_bb-bbbbbbbbb"}, {0, "qe-bb"}, {0, "qe_bb-bbbbbbbbb"},
    {0, "qf-b"}, {0, "qf_b"}, {0, "qf-b_c"}, {0, "qf_b_c"},
    {1, "en-qg"}, {0, "en_qg"}, {1, "en-qg"}, {0, "en-qg"}, {0, "en_qg"},
    {1, "en_qh"}, {1, "en_qh-b1"}, {1, "EN-b1"}, {4, "hi-b1"}, {4, "hi_b1"}, {4, "ja-b1"}, {4, "ja_JP"},
    {1, "mn-Mong-b1"}, {1, "mn-Mong_b1"}, {1, "mn-Cyrl-b1"}, {1, "mn-b1"}, {1, "hi-Latn-b1"}, {1, "ks-Arab-b1"},
    {1, "qi-bbbb_bb"}, {0, "qi-bbbb_bb"}, {0, "qi-bbbb-bb"}, {0, "qi-bbbb_bb"},
    {3, "de_DE_phoneb"}, {0, "de-DE-phoneb"}, {0, "zh-CHS"}, {0, "ja-JP_radstr"},
};

/* 同じ名前の形式を先に作っても、置き換えは変わらない。 */
static void after_format(void) {
    void *got;
    length_of = 0;
    text("qj-bb");
    line("format", (DWORD)SLOT(factory, 15, CREATEFORMAT)(factory, ARIAL, NULL, 400, 0, 5, F_ONE, name, &got));
}

static DWORD tail_of;

static DWORD WINAPI each(const WCHAR *given, DWORD flags, DWORD param) {
    static const char *const TAILS[] = {"", "-b1", "-bbbbb"};
    (void)flags;
    (void)param;
    length_of = 0;
    while (*given != 0) {
        push(*given);
        given++;
    }
    text(TAILS[tail_of]);
    check();
    return 1;
}

static void error_of(const char *given, DWORD method) {
    void *got = (void *)MARK;
    HRESULT hr;
    length_of = 0;
    text(given);
    SetLastError(MARK);
    hr = SLOT(factory, 22, SUBSTITUTE)(factory, method, name, 0, &got);
    made(" error", hr, got);
}

void entry(void) {
    static const char *const BAD[] = {"x", "not a locale", "x", "a b", "aaaaaaaaa", "aa-aaaaaaaaa", "aa-", "-aa", "1", "11", "aa.aa", "aa-b", "aa_b", "aa_b_c", "aa-bbbb", "aa-bbb_b", "not a locale"};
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
    put("order\r\n");
    for (i = 0; i < COUNT(ORDER); i++) {
        put_hex(ORDER[i].method);
        put(" ");
        put(ORDER[i].name);
        error_of(ORDER[i].name, ORDER[i].method);
    }
    after_format();
    error_of("qj_bb", 0);
    for (tail_of = 0; tail_of < 3; tail_of++) {
        begin("locales");
        EnumSystemLocalesEx((void *)each, 3, 0, NULL);
    }
    short_names();
    parts();
    units();
    long_names(1, '_');
    long_names(2, '-');
    long_names(5, '-');
    long_names(8, '-');
    long_names(9, '-');
    flush();
    line("unlike", unlike);
    put("dwlocale: done\r\n");
    ExitProcess(42);
}
