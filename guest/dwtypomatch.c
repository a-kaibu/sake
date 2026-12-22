/*
 * 活字の家族の方式 (DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC) の全ての家族の、IDWriteFontFamily::GetFirstMatchingFont と GetMatchingFonts の
 * 選び方。書き方は dwmatch.c と同じ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwmatch.h"

typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

void entry(void) {
    static const DWORD SHAPES[][3] = {{400, 5, 0}, {700, 5, 0}, {400, 5, 2}, {300, 4, 0}, {900, 5, 1}, {600, 3, 0}};
    DWORD families, n, i, shown = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwtypomatch");
    release(collection);
    line("typographic", (DWORD)SLOT(factory, 51, MODELFN)(factory, 0, 0, &collection));
    families = SLOT(collection, 3, GETFN)(collection);
    for (n = 0; n < families; n++) {
        void *family = NULL;
        SLOT(collection, 4, ATFN)(collection, n, &family);
        if (!own_font(family)) {
            for (i = 0; i < COUNT(SHAPES); i++) {
                match(shown, family, SHAPES[i][0], SHAPES[i][1], SHAPES[i][2]);
            }
            shown++;
        }
        release(family);
    }
    put("dwtypomatch: done\r\n");
    ExitProcess(42);
}
