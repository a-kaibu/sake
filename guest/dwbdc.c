/*
 * IDWriteTextAnalyzer::AnalyzeBidi の字の分類。
 *
 * - U+1680 より前の字を、三つの文脈に置いたときの階層。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwbidc.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwbdc");
    line("analyzer", (DWORD)SLOT(factory, 21, ANALYZERFN)(factory, &analyzer));
    classes(0, 0x167f);
    line("analyzer-release", release(analyzer));
    put("dwbdc: done\r\n");
    ExitProcess(42);
}
