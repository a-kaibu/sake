/*
 * IDWriteTextAnalyzer::AnalyzeBidi。
 *
 * - 受け手の SetBidiLevel に渡す、明示の階層と解決した階層の区切りと、渡し手と受け手を呼ぶ順。
 * - 段落の向き、範囲の途中、失敗と NULL。
 * - 決まった種の乱数で作った文章 (右から書く字、数字、記号、括弧の組、区切り、埋め込みの符号) の階層。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwbidi.h"

static DWORD wide_length(const WCHAR *s) {
    DWORD n = 0;
    for (; s[n] != 0; n++) {}
    return n;
}

static void run(const char *name, const WCHAR *string, DWORD direction, DWORD position, DWORD length) {
    HRESULT hr;
    add(name);
    add_field(" ", direction);
    add_field(" ", position);
    add_field(" ", length);
    flush();
    source_reading = direction;
    hr = analyze(string, wide_length(string), position, length);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
}
/* 解決した階層を一文字ずつ書く (62 まで)。 */
static void add_levels(const unsigned char *levels, DWORD count) {
    static char one[2];
    DWORD i;
    for (i = 0; i < count; i++) {
        one[0] = (char)('0' + levels[i]);
        add(one);
    }
}
static DWORD seed = 12345;
static DWORD random_below(DWORD n) {
    seed = seed * 1103515245u + 12345u;
    return (seed >> 16) % n;
}
/* 初めの 11 は括弧の無い字、続く 4 は括弧、残りは埋め込みの符号。 */
static const WCHAR ALPHABET[] = {'a', 0x05d0, 0x0627, '1', 0x0661, '+', '%', ',', ' ', 0x0300, 0x2067, '(', ')', '[', ']', 0x202a, 0x202b, 0x202c, 0x202d, 0x202e};
static const WCHAR SEPARATORS[] = {'\n', '\t', 0x2029};
/* 括弧の組か埋め込みの符号と、区切りを混ぜた文章を `count` 個。 */
static void randoms(DWORD count, BOOL brackets, BOOL codes, DWORD separators, DWORD most) {
    static WCHAR s[64], pool[32];
    DWORD n, i, size = 0;
    for (i = 0; i < COUNT(ALPHABET); i++) {
        if (i < 11 || (i < 15 && brackets) || (i >= 15 && codes)) {
            pool[size++] = ALPHABET[i];
        }
    }
    for (n = 0; n < count; n++) {
        DWORD len = 1 + random_below(most);
        source_reading = random_below(2);
        for (i = 0; i < len; i++) {
            DWORD pick = random_below(size + separators);
            s[i] = pick < size ? pool[pick] : SEPARATORS[pick - size];
        }
        s[len] = 0;
        add_number(source_reading);
        add(" ");
        for (i = 0; i < len; i++) {
            add_hex(s[i], 4);
        }
        analyze(s, len, 0, len);
        add(" ");
        add_levels(level_of, len);
        add(" ");
        add_levels(explicit_of, len);
        flush();
    }
}
void entry(void) {
    static const WCHAR *const MIXED[] = {L"abc def", L"abc \x05d0\x05d1\x05d2 def", L"\x05d0\x05d1 12, abc!", L"a  \n\x05d0  \n", L"\x05d0 \t a", L"a \x202b b \x202c c", L"a \x2067 b \x2069 c", L"\x05d0(a[1]\x05d1)", L"ab\x2029\x05d0\x05d1\x2029" L"cd", L"x\xd802\xdc00y", L"\x202e" L"abc\x202c", L"a\x200f" L"1", L"   ", L"\x05d0\x05d0\x05d0   "};
    DWORD i, d;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwbdi");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    sink_shown = 1;
    source_shown = 1;
    for (d = 0; d < 2; d++) {
        for (i = 0; i < COUNT(MIXED); i++) {
            run("mixed", MIXED[i], d, 0, wide_length(MIXED[i]));
        }
        run("part", MIXED[1], d, 5, 4);
        run("part", MIXED[1], d, 2, 9);
        run("part", MIXED[3], d, 1, 5);
    }
    run("empty", MIXED[0], 0, 2, 0);
    run("reading2", MIXED[1], 2, 0, 11);
    run("reading3", MIXED[1], 3, 0, 11);
    run("reading9", MIXED[1], 9, 0, 11);
    sink_failing = (HRESULT)0x80004321u;
    run("sink-fails", MIXED[1], 0, 0, 11);
    sink_failing = 1;
    run("sink-false", MIXED[1], 0, 0, 11);
    sink_failing = 0;
    source_failing = (HRESULT)0x80001234u;
    source_fails_from = 0;
    run("source-fails", MIXED[1], 0, 0, 11);
    source_failing = 0;
    locale_failing = (HRESULT)0x80001235u;
    run("locale-fails", MIXED[1], 0, 0, 11);
    locale_failing = 0;
    locale_most = 2;
    run("locale-short", MIXED[1], 0, 0, 11);
    locale_most = 0;
    run("locale-none", MIXED[1], 0, 0, 11);
    locale_most = 0xFFFFFFFFu;
    source_shown = 0;
    sink_shown = 0;
    {
        ANALYZEFN call = SLOT(analyzer, 4, ANALYZEFN);
        line("null-source-empty", (DWORD)call(analyzer, NULL, 0, 0, (void *)&sink));
        line("null-sink-empty", (DWORD)call(analyzer, (void *)&source, 0, 0, NULL));
        line("null-source", (DWORD)call(analyzer, NULL, 0, 1, (void *)&sink));
        line("null-sink", (DWORD)call(analyzer, (void *)&source, 0, 1, NULL));
    }
    /* 括弧の組と区切り (符号なし)、括弧も符号も無い文章、符号だけの文章 (タブは使わない)。 */
    randoms(500, TRUE, FALSE, 3, 24);
    randoms(100, FALSE, FALSE, 3, 16);
    randoms(200, FALSE, TRUE, 0, 16);
    line("analyzer-release", release(analyzer));
    put("dwbdi: done\r\n");
    ExitProcess(42);
}
