/*
 * IDWriteTextAnalyzer::AnalyzeLineBreakpoints。
 *
 * - 分析の作り方と、参照の数と、受け付けるインターフェイス。
 * - 文字の渡し手が分けて答えるときに尋ねる位置の順と、範囲の前後を尋ねること。
 * - 範囲の前後の文章がある場合の、端の折り返し。
 * - 全ての 16 ビットの文字を、a と a で挟んだ値。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

typedef HRESULT(WINAPI *ANALYZERFN)(void *self, void **got);
typedef HRESULT(WINAPI *ANALYZEFN)(void *self, void *source, DWORD position, DWORD length, void *sink);

static void *analyzer;
static unsigned char got[70000];
static DWORD got_position, got_length, sets;
static HRESULT sink_failing;
static BOOL sink_shown;

static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **out_) {
    (void)self, (void)iid;
    add("  sink query");
    flush();
    *out_ = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_count(void *self) {
    (void)self;
    add("  sink reference");
    flush();
    return 1;
}
static HRESULT WINAPI sink_unused(void *self, DWORD position, DWORD length, const void *a) {
    (void)self, (void)position, (void)length, (void)a;
    add("  sink unused");
    flush();
    return 0;
}
static HRESULT WINAPI sink_breaks(void *self, DWORD position, DWORD length, const unsigned char *breaks_) {
    DWORD i;
    (void)self;
    sets++;
    got_position = position;
    got_length = length;
    for (i = 0; i < length && position + i < sizeof got; i++) {
        got[position + i] = breaks_[i];
    }
    if (sink_shown) {
        add_field("  sink set ", position);
        add_field(" ", length);
        flush();
    }
    return sink_failing;
}
static const void *const SINK_METHODS[] = {(const void *)sink_query, (const void *)sink_count, (const void *)sink_count, (const void *)sink_unused, (const void *)sink_breaks, (const void *)sink_unused, (const void *)sink_unused};
static const void *const *sink = SINK_METHODS;
static HRESULT analyze(const WCHAR *string, DWORD total, DWORD position, DWORD length) {
    DWORD i;
    source_text = string;
    source_length = total;
    source_locale = (const WCHAR *)L"en-us";
    sets = 0;
    got_length = 0;
    for (i = 0; i < position + length && i < sizeof got; i++) {
        got[i] = 0xEE;
    }
    return SLOT(analyzer, 6, ANALYZEFN)(analyzer, (void *)&source, position, length, (void *)&sink);
}
static void dumped(DWORD position, DWORD length) {
    DWORD i;
    for (i = position; i < position + length; i++) {
        add(" ");
        add_hex(got[i], 2);
        if (at > 7000) {
            flush();
        }
    }
    flush();
}

static DWORD wide_length(const WCHAR *s) {
    DWORD n = 0;
    for (; s[n] != 0; n++) {}
    return n;
}
#define TEXT_(s) ((const WCHAR *)L##s)

static HRESULT before_failing;
static BOOL before_empty;
static HRESULT WINAPI chunk_before(void *self, DWORD position, const WCHAR **text_before, DWORD *length) {
    DWORD n = position > 0 && position <= source_length ? position : 0;
    (void)self;
    source_asked("before", position);
    if (before_empty) {
        n = 0;
    }
    if (source_chunk != 0 && n > source_chunk) {
        n = source_chunk;
    }
    *text_before = n != 0 ? source_text + position - n : NULL;
    *length = n;
    return before_failing;
}
static const void *const CHUNK_METHODS[] = {(const void *)source_query, (const void *)source_count, (const void *)source_count, (const void *)source_at, (const void *)chunk_before, (const void *)source_direction, (const void *)source_named, (const void *)source_numbers};

static void run(const char *name, const WCHAR *string, DWORD position, DWORD length) {
    HRESULT hr;
    add(name);
    add_field(" ", position);
    add_field(" ", length);
    add_field(" chunk=", source_chunk);
    flush();
    hr = analyze(string, wide_length(string), position, length);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" sets=", sets);
    dumped(position, length);
}
/* 全ての 16 ビットの文字を a と a で挟んで改行で区切り、256 字ずつまとめて分析する。文字ごとの三つの値の続く範囲を書く。 */
static void table(void) {
    static WCHAR s[1024];
    DWORD c, i, first = 0, last = 0;
    for (c = 0; c < 0x10000; c += 256) {
        for (i = 0; i < 256; i++) {
            s[4 * i] = 'a';
            s[4 * i + 1] = (WCHAR)(c + i);
            s[4 * i + 2] = 'a';
            s[4 * i + 3] = '\n';
        }
        analyze(s, 1024, 0, 1024);
        for (i = 0; i < 256; i++) {
            DWORD value = (DWORD)got[4 * i] << 16 | (DWORD)got[4 * i + 1] << 8 | got[4 * i + 2];
            if (c + i == 0) {
                last = value;
            } else if (value != last) {
                add_hex(first, 4);
                add("-");
                add_hex(c + i - 1, 4);
                add("=");
                add_hex(last, 6);
                add(" ");
                if (at > 200) {
                    flush();
                }
                first = c + i;
                last = value;
            }
        }
    }
    add_hex(first, 4);
    add("-ffff=");
    add_hex(last, 6);
    flush();
}
typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);
static const GUID IIDS[] = {
    {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}},
    {0xb7e6163e, 0x7f46, 0x43b4, {0x84, 0xb3, 0xe4, 0xe6, 0x24, 0x9c, 0x36, 0x5d}},
    {0x80dad800, 0xe21f, 0x4e83, {0x96, 0xce, 0xbf, 0xcc, 0xe5, 0x00, 0xdb, 0x7c}},
    {0x553a9ff3, 0x5693, 0x4df7, {0xb5, 0x2b, 0x74, 0x80, 0x6f, 0x7f, 0x2e, 0xb9}},
};
static void creation(void) {
    void *second = NULL;
    DWORD i;
    DWORD before_ = add_ref(factory);
    release(factory);
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    line("factory-refs", add_ref(factory) - before_);
    release(factory);
    line("again", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &second));
    line("same", second == analyzer);
    line("analyzer-refs", add_ref(analyzer));
    release(analyzer);
    for (i = 0; i < COUNT(IIDS); i++) {
        void *got = NULL;
        HRESULT hr = SLOT(analyzer, 0, QUERYFN)(analyzer, &IIDS[i], &got);
        add_field("query ", i);
        add(" ");
        add_hex((DWORD)hr, 8);
        add_field(" same=", got == analyzer);
        flush();
        if (got != NULL) {
            release(got);
        }
    }
    line("second-release", release(second));
}

void entry(void) {
    static const char *const NAMES[] = {"plain", "pairend", "pairmid", "lonehigh", "open", "crlf", "mark", "flags", "hyphen", "dash", "quote", "number", "zwsp", "jamo"};
    const WCHAR *strings[14];
    DWORD i, c, p, l;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwlbr");
    creation();
    source = CHUNK_METHODS;
    strings[0] = TEXT_("abcdefg");
    strings[1] = TEXT_("abc\xd840\xdc00");
    strings[2] = TEXT_("a\xd840\xdc00" "bcd");
    strings[3] = TEXT_("abc\xd840");
    strings[4] = TEXT_("( a) x");
    strings[5] = TEXT_("a\r\nb\nc");
    strings[6] = TEXT_("e\x0301 \x0301x");
    strings[7] = TEXT_("\xd83c\xddef\xd83c\xddf5\xd83c\xdde6\xd83c\xddfa");
    strings[8] = TEXT_("a-b -1 x");
    strings[9] = TEXT_("x\x2014 \x2014y");
    strings[10] = TEXT_("\" (a\" )");
    strings[11] = TEXT_("$ 12.5% a");
    strings[12] = TEXT_("a\x200b  b");
    strings[13] = TEXT_("\x1100\x1161\x11a8\x1100");
    source_shown = 1;
    for (i = 0; i < 4; i++) {
        for (c = 1; c <= 5; c++) {
            source_chunk = c;
            for (l = 1; l <= wide_length(strings[i]); l++) {
                run(NAMES[i], strings[i], 0, l);
            }
        }
    }
    for (c = 1; c <= 3; c++) {
        source_chunk = c;
        for (p = 1; p < 6; p++) {
            run(NAMES[2], strings[2], p, 6 - p);
        }
    }
    source_chunk = 0;
    source_shown = 0;
    for (i = 4; i < 14; i++) {
        DWORD total = wide_length(strings[i]);
        for (p = 0; p < total; p++) {
            for (l = 1; p + l <= total; l++) {
                run(NAMES[i], strings[i], p, l);
            }
        }
    }
    source_shown = 1;
    before_failing = (HRESULT)0x80001236u;
    run("before-fails", strings[0], 2, 3);
    before_failing = 0;
    source_failing = (HRESULT)0x80001237u;
    source_fails_from = 5;
    run("after-fails", strings[0], 0, 5);
    source_failing = 0;
    run("huge-position", strings[0], 7, 0);
    sink_shown = 1;
    sink_failing = (HRESULT)0x80004321u;
    run("sink-fails", strings[0], 0, 7);
    sink_failing = 1;
    run("sink-false", strings[0], 0, 7);
    sink_failing = 0;
    locale_failing = (HRESULT)0x80001235u;
    run("locale-fails", strings[0], 0, 7);
    locale_failing = 0;
    sink_shown = 0;
    source_shown = 0;
    {
        static const WCHAR *const MIXED[] = {L"one two-three 4,5 (six) \"seven\"", L"a  b\tc\x00a0" L"d\x3000" L"e\x2003" L"f\x200b" L"g", L"a\r\nb\nc\rd\x2028" L"e\x2029" L"f\x0085" L"g\x000b" L"h\x000c" L"i\n\n", L"co\x00adop\x00ad a\x00ad", L"\x65e5\x672c\x3002\x8a9e\x300c\x3042\x300d\x3063\x30fc", L"a\xd840\xdc00" L"b\xd83d\xde00\xd83d\xde00 \xd83c\xddef\xd83c\xddf5\xd83c\xdde6", L"a\xd840" L"b\xdc00" L"c\xd840", L"$100.50% 1/2 a.b,c:d;e!f?g... x\x2014\x2014y", L"e\x0301 \x0301" L"a\x200d" L"b\x2060" L"c \x200b d"};
        for (i = 0; i < COUNT(MIXED); i++) {
            run("mixed", MIXED[i], 0, wide_length(MIXED[i]));
        }
    }
    source = SOURCE_METHODS;
    table();
    source = CHUNK_METHODS;
    source_shown = 1;
    before_empty = 1;
    run("before-empty", strings[5], 3, 2);
    before_empty = 0;
    sink_shown = 1;
    run("ends-crlf", strings[5], 0, 5);
    run("ends-lf", strings[5], 1, 2);
    run("ends-cr", strings[5], 0, 2);
    run("ends-chunk-lf", strings[5], 0, 3);
    source_chunk = 2;
    run("ends-chunk-lf", strings[5], 0, 3);
    run("ends-chunk-lf", strings[5], 0, 5);
    source_chunk = 0;
    sink_shown = 0;
    source_shown = 0;
    {
        ANALYZEFN call = SLOT(analyzer, 6, ANALYZEFN);
        line("null-source-empty", (DWORD)call(analyzer, NULL, 0, 0, (void *)&sink));
        line("null-sink-empty", (DWORD)call(analyzer, (void *)&source, 0, 0, NULL));
        line("null-source", (DWORD)call(analyzer, NULL, 0, 1, (void *)&sink));
        line("null-sink", (DWORD)call(analyzer, (void *)&source, 0, 1, NULL));
    }
    line("analyzer-release", release(analyzer));
    put("dwlbr: done\r\n");
    ExitProcess(42);
}
