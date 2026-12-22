/*
 * 更新を確かめた後の、活字の家族の方式 (DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC) のシステムの書体の集まり (IDWriteFactory6::GetSystemFontCollection) の全ての家族と書体。
 * 書き方は dwfonts.c と同じ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwall.h"

typedef HRESULT(WINAPI *MODELFN)(void *self, BOOL downloadable, DWORD model, void **collection);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwtypofresh");
    release(collection);
    SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 1);
    release(collection);
    line("typographic", (DWORD)SLOT(factory, 51, MODELFN)(factory, 0, 0, &collection));
    put_collection();
    put("dwtypofresh: done\r\n");
    ExitProcess(42);
}
