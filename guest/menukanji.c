/*
 * 932 の漢字と他の文字の組の幅に、メニューの行の字詰めが無いことを確かめるゲスト (体験版 4025deebff58・2199ecb690a9)。漢字と
 * 他の全ての文字の組は多いので guest/menupairs.c と分け、日本語版 Windows 実機 (808) の出力 guest/menukanji.txt を
 * crates/sake/build/menu.rs が読む (CI の Windows は 1252 なので golden を持たない)。
 *
 * - "kanji.XX" (XX は先の文字のバイト): 漢字でない全ての文字と全ての漢字を代わりばんこに並べた名前のうち、幅が和と違うものの
 *   差の絶対値の合計。
 * - "kanji.all": 漢字だけを並べた名前の同じ合計。
 */
#include "menupairs.h"

void entry(void) {
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare("menukanji: start\r\n");
    alone(kanji, kanji_widths, kanjis);
    report("kanji.all", NO_CODE, runs(NO_CODE, 0, kanji, kanji_widths, kanjis));
    for (j = 0; j < total; j++) {
        report("kanji.", chars[j], runs(chars[j], single[j], kanji, kanji_widths, kanjis));
    }
    put("menukanji: end\r\n");
    ExitProcess(42);
}
