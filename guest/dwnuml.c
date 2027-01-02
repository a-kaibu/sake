/*
 * IDWriteTextAnalyzer::AnalyzeNumberSubstitution の、地域ごとの置き換え。
 *
 * - 列挙される全ての地域の、方法 0・1・3・4 の置き換えを、字のない段落の初めと、各用字系の字の後の数字で調べる。
 *   地域ごとに、方法の順の印の並び (下の位から LETTERS の順) を書く。
 * - sake の地域の表は、この出力から build.rs が作る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwnumbers.h"

#define CALLBACK __stdcall
typedef long LPARAM;
__declspec(dllimport) void *WINAPI GetModuleHandleA(const char *name);
__declspec(dllimport) void *WINAPI GetProcAddress(void *module, const char *name);
typedef BOOL(CALLBACK *LOCALEFN)(WCHAR *name, DWORD flags, LPARAM param);
typedef BOOL(WINAPI *ENUMLOCALES)(LOCALEFN each, DWORD flags, LPARAM param, void *reserved);

/* 初め、Latin、Cyrillic、Greek、Hebrew、Arabic、Thaana、N'Ko、Syriac、Devanagari、Bengali、Gurmukhi、Gujarati、Oriya、Tamil、Telugu、
 * Kannada、Malayalam、Sinhala、Thai、Lao、Tibetan、Myanmar、Khmer、Mongolian、Ethiopic、Han、かな、RLE、RLM、LRM。 */
static const WCHAR LETTERS[] = {0, 'a', 0x0431, 0x03b1, 0x05d0, 0x0627, 0x078b, 0x07d3, 0x0710, 0x0915, 0x0985, 0x0a05, 0x0a85, 0x0b05, 0x0b85, 0x0c05, 0x0c85, 0x0d05, 0x0d85, 0x0e01, 0x0e81, 0x0f40, 0x1000, 0x1780, 0x1820, 0x12a0, 0x4e2d, 0x3042, 0x202b, 0x200f, 0x200e};
static WCHAR probe[128];
static DWORD digit_at[COUNT(LETTERS)], probe_length;

static DWORD mask(void) {
    static const DWORD PLAN[] = {0x10000, 1};
    DWORD i, found = 0;
    for (i = 0; i < probe_length; i++) {
        marked[i] = 0;
    }
    sink_marking = TRUE;
    analyze(probe, 0, probe_length, 0, PLAN, 1);
    sink_marking = FALSE;
    for (i = 0; i < COUNT(LETTERS); i++) {
        if (marked[digit_at[i]] != 0) {
            found |= 1u << i;
        }
    }
    return found;
}
static BOOL CALLBACK locale_line(WCHAR *name, DWORD flags, LPARAM param) {
    static const DWORD METHODS[] = {0, 1, 3, 4};
    DWORD i;
    (void)flags, (void)param;
    add("L ");
    add_wide(name);
    for (i = 0; i < 4; i++) {
        add(" ");
        if (make(1, METHODS[i], name) != 0) {
            add("failed");
            continue;
        }
        add_hex(mask(), 8);
    }
    flush();
    return TRUE;
}
void entry(void) {
    DWORD i;
    ENUMLOCALES each;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwnuml");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    for (i = 0; i < COUNT(LETTERS); i++) {
        if (LETTERS[i] != 0) {
            probe[probe_length++] = LETTERS[i];
        }
        digit_at[i] = probe_length;
        probe[probe_length++] = '1';
        probe[probe_length++] = 0x2029;
    }
    each = (ENUMLOCALES)GetProcAddress(GetModuleHandleA("kernel32.dll"), "EnumSystemLocalesEx");
    /* LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL。 */
    each(locale_line, 3, 0, NULL);
    release(created[1]);
    line("analyzer-release", release(analyzer));
    put("dwnuml: done\r\n");
    ExitProcess(42);
}
