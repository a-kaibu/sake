/*
 * IDWriteTextAnalyzer::AnalyzeNumberSubstitution。
 *
 * - 渡し手と受け手を呼ぶ順、置き換えの参照の数、分けて答える置き換え、長さの溢れ、失敗と NULL。
 * - 置き換える数字と区切り、文脈の置き換えの字と段落の区切り。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwnumbers.h"

static void run(const char *name, const WCHAR *string, DWORD position, DWORD length, DWORD direction, const DWORD *plan, DWORD count) {
    add(name);
    add_field(" ", position);
    add_field(" ", length);
    add_field(" ", direction);
    flush();
    line(" hr", (DWORD)analyze(string, position, length, direction, plan, count));
}
static void whole(const char *name, const WCHAR *string, DWORD direction) {
    static const DWORD PLAN[] = {0x10000, 1};
    DWORD total = 0;
    while (string[total] != 0) {
        total++;
    }
    run(name, string, 0, total, direction, PLAN, 1);
}
void entry(void) {
    static const WCHAR TEXT[] = L"abc 123 \x0627 456 def";
    static const DWORD NOTHING[] = {100, 0}, ONE[] = {100, 1}, PARTS[] = {2, 1, 3, 2, 4, 0, 100, 3}, SAME[] = {2, 1, 3, 1, 100, 1}, NONE[] = {2, 0, 3, 0, 100, 0};
    static const DWORD ZERO[] = {0, 1}, LATER_ZERO[] = {3, 1, 0, 2}, MAX[] = {0xFFFFFFFFu, 1}, WRAP[] = {3, 1, 0xFFFFFFFFu, 2}, FITS[] = {3, 1, 0xFFFFFFFCu, 2}, OVER[] = {3, 1, 0xFFFFFFFDu, 2};
    static const WCHAR DIGITS[] = L"\x0627 0123456789 12.5% 1,234.5 -3+4=7 $9 #8 (6) 1/2 3:4 ";
    static const WCHAR SEPARATORS[] = L"1\x066b" L"2 1\x066c" L"2 1\x00a0" L"2 1 000 1\x2212" L"2 1%% %%1 1..2 1.,2 1\x2030 1\x066a \x06f1,\x06f2 \x0661.5 5.\x0661 \xff11,\xff12 1\xff05 .5 5. ,5 5, %";
    static const WCHAR MIXED[] = L"1 \x0627 2 a 3 \x05d0 4\n5 \x0628\n6 \x0e01 7 \x0915 8 \x0623 , . 9 . a 1.\x0627.2 \x0661 3 \x061c 4 a \x202a 5 \x202b 6 \x200f 7";
    /* 二つに分ける答え。1 は文脈の ar、2 は文脈の th、3 は置き換えない。 */
    static const DWORD AR_AR[] = {2, 1, 100, 1}, NULL_AR[] = {2, 0, 100, 1}, TH_AR[] = {2, 2, 100, 1}, NONE_AR[] = {2, 3, 100, 1}, AR_TH[] = {2, 1, 100, 2}, AR_NULL_AR[] = {2, 1, 2, 0, 100, 1};
    static const WCHAR *const STRINGS[] = {L"\x0627 1 1", L"\x0e01 1 1", L"1 1 1", L"\x0627 1,1", L"\x0627 11%"};
    static const DWORD *const PLANS[] = {AR_AR, NULL_AR, TH_AR, NONE_AR, AR_TH, AR_NULL_AR};
    static const DWORD COUNTS[] = {2, 2, 2, 2, 2, 3};
    static const WCHAR CONTROLS[] = {'\t', '\n', 0x0b, 0x0c, '\r', 0x1c, 0x1d, 0x1e, 0x1f, ' ', 0x85, 0xa0, 0x2028, 0x2029, 0xfffc, 0x200e, 0x200f, 0x2066, 0x2067, 0x2068, 0x2069, 0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0xfeff, 0x061c};
    static WCHAR s[512];
    DWORD total = 17, i, k, d, n = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwnum");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    line("create", (DWORD)make(1, 3, (const WCHAR *)L"ar-eg"));
    line("create", (DWORD)make(2, 3, (const WCHAR *)L"fa-ir"));
    line("create", (DWORD)make(3, 2, (const WCHAR *)L"ar-eg"));
    source_shown = 1;
    run("nothing", TEXT, 0, total, 0, NOTHING, 1);
    run("one", TEXT, 0, total, 0, ONE, 1);
    line("references", count_of(created[1]));
    run("parts", TEXT, 0, total, 0, PARTS, 4);
    run("same", TEXT, 0, total, 0, SAME, 3);
    run("none", TEXT, 0, total, 0, NONE, 3);
    run("middle", TEXT, 5, 7, 0, PARTS, 4);
    run("later", TEXT, 10, 7, 0, ONE, 1);
    run("zero", TEXT, 0, total, 0, ZERO, 1);
    run("later-zero", TEXT, 0, total, 0, LATER_ZERO, 2);
    run("max", TEXT, 2, 5, 0, MAX, 1);
    run("wrap", TEXT, 2, 9, 0, WRAP, 2);
    run("fits", TEXT, 0, total, 0, FITS, 2);
    run("over", TEXT, 0, total, 0, OVER, 2);
    run("empty", TEXT, 2, 0, 0, ONE, 1);
    run("reading4", TEXT, 0, total, 4, ONE, 1);
    source_failing = (HRESULT)0x80001235u;
    run("text-fails", TEXT, 0, total, 0, ONE, 1);
    source_failing = 0;
    numbers_failing = (HRESULT)0x80001234u;
    run("source-fails", TEXT, 0, total, 0, ONE, 1);
    numbers_failing = 1;
    run("source-false", TEXT, 0, total, 0, PARTS, 4);
    numbers_failing = 0;
    sink_failing = (HRESULT)0x80004321u;
    run("sink-fails", TEXT, 0, total, 0, PARTS, 4);
    sink_failing = 1;
    run("sink-false", TEXT, 0, total, 0, PARTS, 4);
    sink_failing = 0;
    line("references", count_of(created[1]));
    for (i = 0; i < 4; i++) {
        ANALYZEFN call = SLOT(analyzer, 5, ANALYZEFN);
        plan_count = 1;
        plan_at = 0;
        plan_length[0] = 100;
        plan_which[0] = 1;
        line("null", (DWORD)call(analyzer, i & 1 ? NULL : (void *)&planned, 0, i & 2 ? 0 : 1, i & 1 ? (void *)&sink : NULL));
    }
    source_shown = 0;
    for (k = 0; k < 7; k++) {
        add_field("method ", k);
        flush();
        line(" hr", (DWORD)make(1, k, (const WCHAR *)L"ar-eg"));
        if (created[1] != NULL) {
            whole("digits", DIGITS, 0);
            whole("separators", SEPARATORS, 0);
            whole("mixed", MIXED, 0);
            whole("mixed-rtl", MIXED, 1);
        }
    }
    make(1, 1, (const WCHAR *)L"ar-eg");
    make(2, 1, (const WCHAR *)L"th-th");
    for (d = 0; d < 2; d++) {
        for (i = 0; i < COUNT(STRINGS); i++) {
            for (k = 0; k < COUNT(PLANS); k++) {
                DWORD length = 0;
                while (STRINGS[i][length] != 0) {
                    length++;
                }
                add_field("split ", i);
                add_field(" ", k);
                add_field(" ", d);
                flush();
                line(" hr", (DWORD)analyze(STRINGS[i], 0, length, d, PLANS[k], COUNTS[k]));
            }
        }
    }
    for (i = 0; i < COUNT(CONTROLS); i++) {
        s[n++] = 0x2029;
        s[n++] = 0x0627;
        s[n++] = CONTROLS[i];
        s[n++] = '1';
        s[n++] = 0x2029;
        s[n++] = 'a';
        s[n++] = CONTROLS[i];
        s[n++] = '1';
    }
    s[n] = 0;
    whole("controls", s, 0);
    whole("controls-rtl", s, 1);
    for (i = 1; i < 4; i++) {
        release(created[i]);
    }
    line("analyzer-release", release(analyzer));
    put("dwnum: done\r\n");
    ExitProcess(42);
}
