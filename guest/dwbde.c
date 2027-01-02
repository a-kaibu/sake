/*
 * IDWriteTextAnalyzer::AnalyzeBidi の字の分類。
 *
 * - U+1680 から U+30FF までの字と、右から書く字の面、異体字の選択などの字を、三つの文脈に置いたときの階層。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwbidc.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwbde");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    classes(0x1680, 0x30ff);
    classes(0xfb00, 0xfeff);
    classes(0x10800, 0x108ff);
    classes(0xe0000, 0xe01ff);
    line("analyzer-release", release(analyzer));
    put("dwbde: done\r\n");
    ExitProcess(42);
}
