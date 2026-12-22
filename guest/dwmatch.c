/*
 * IDWriteFontFamily::GetFirstMatchingFont と GetMatchingFonts の選び方。傾き・太さ・幅の書体の揃い方が違う家族で、頼む値の組ごとに、
 * 選ばれた書体の並び (太さ・幅・傾き・模倣・ファイルの名前) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwmatch.h"

void entry(void) {
    static const DWORD FAMILIES[] = {0, 1, 2, 12, 14, 16, 33, 47, 48, 53, 70, 73, 76};
    static const DWORD WEIGHTS[] = {1, 100, 200, 300, 325, 350, 375, 400, 450, 500, 550, 551, 600, 650, 700, 750, 800, 900, 950, 999};
    static const DWORD FEW[] = {1, 400, 600, 700, 900};
    static const DWORD STRETCHES[] = {1, 2, 3, 4, 6, 7, 9};
    DWORD n, i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwmatch");
    for (n = 0; n < COUNT(FAMILIES); n++) {
        void *family = NULL;
        SLOT(collection, 4, ATFN)(collection, FAMILIES[n], &family);
        add_field("family.", FAMILIES[n]);
        name_of(family);
        flush();
        for (k = 0; k < 3; k++) {
            for (i = 0; i < COUNT(WEIGHTS); i++) {
                match(FAMILIES[n], family, WEIGHTS[i], 5, k);
            }
        }
        for (k = 0; k < COUNT(STRETCHES); k++) {
            for (i = 0; i < COUNT(FEW); i++) {
                match(FAMILIES[n], family, FEW[i], STRETCHES[k], 0);
            }
        }
        release(family);
    }
    put("dwmatch: done\r\n");
    ExitProcess(42);
}
