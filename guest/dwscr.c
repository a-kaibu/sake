/*
 * IDWriteTextAnalyzer::AnalyzeScript。
 *
 * - 字の並びごとの、受け手に渡す区切りと用字系の番号と字の形の印。
 * - 渡し手と受け手を呼ぶ順と、範囲の途中から分析するとき、失敗と NULL。
 *
 * 全ての字の用字系の番号は dwsct*.c が測る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwscript.h"

static DWORD wide_length(const WCHAR *s) {
    DWORD n = 0;
    for (; s[n] != 0; n++) {}
    return n;
}
static void run(const char *name, const WCHAR *string, DWORD position, DWORD length) {
    HRESULT hr;
    add(name);
    add_field(" ", position);
    add_field(" ", length);
    flush();
    hr = analyze(string, wide_length(string), position, length);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
}
void entry(void) {
    static const WCHAR *const MIXED[] = {L"abc def", L"abc \x3042\x3044 \x6f22 \x30ab!", L"(\x05d0\x05d1) a.", L"123 \x0627\x0628 456", L"  \x03b1  ", L"1, 2", L"a\x0301\x3099", L"\x3042\x30fc\x30a2\x30fc", L"\x0915\x094d\x200d\x0937 x", L"e\r\n\x0e01\x0e02\n", L"\xd840\xdc00\xd83d\xde00\xfe0f a\xd800", L"x\x200d\x200c\x00ad y", L"[a] \x4e00 [\x4e00] \x201cq\x201d", L"a\t. b", L"a\t.", L"\x03b1\n.a", L"1\ta", L".\n\x03b1", L".\t.", L"a\xd800.", L"\xd800.a", L".\xd800" L"a", L"a\x0378.\x03b1", L"\x0378..", L".\x0378", L"\x03b1.\x180b.a", L".\x180b" L"a", L"a\x180b.", L"a.\t.\x03b1", L"a\xdc00\xd800" L"b", L"\t\t\r\n\t", L"a\x0300\x0300" L"b", L"\x0300" L"a", L"a \x200d \x03b1", L"\xfe0f" L"a", L"\t\xfe0f", L"\t\xfe0f.", L"a\t\xfe0f"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwscr");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    sink_shown = 1;
    source_shown = 1;
    for (i = 0; i < COUNT(MIXED); i++) {
        run("mixed", MIXED[i], 0, wide_length(MIXED[i]));
    }
    run("part", MIXED[1], 3, 4);
    run("part", MIXED[1], 4, 6);
    run("part", MIXED[10], 1, 3);
    run("empty", MIXED[0], 2, 0);
    sink_failing = (HRESULT)0x80004321u;
    run("sink-fails", MIXED[1], 0, wide_length(MIXED[1]));
    sink_failing = 1;
    run("sink-false", MIXED[1], 0, wide_length(MIXED[1]));
    sink_failing = 0;
    source_failing = (HRESULT)0x80001234u;
    source_fails_from = 0;
    run("source-fails", MIXED[1], 0, wide_length(MIXED[1]));
    source_failing = 0;
    source_shown = 0;
    sink_shown = 0;
    {
        ANALYZEFN call = SLOT(analyzer, 3, ANALYZEFN);
        line("null-source-empty", (DWORD)call(analyzer, NULL, 0, 0, (void *)&sink));
        line("null-sink-empty", (DWORD)call(analyzer, (void *)&source, 0, 0, NULL));
        line("null-source", (DWORD)call(analyzer, NULL, 0, 1, (void *)&sink));
        line("null-sink", (DWORD)call(analyzer, (void *)&source, 0, 1, NULL));
    }
    line("analyzer-release", release(analyzer));
    put("dwscr: done\r\n");
    ExitProcess(42);
}
