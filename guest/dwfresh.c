/*
 * 更新を確かめて作り直したシステムの書体の集まり (IDWriteFactory3::GetSystemFontCollection) の全ての家族と書体。
 * 書き方は dwfonts.c と同じ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwall.h"

typedef HRESULT(WINAPI *THIRDFN)(void *self, BOOL downloadable, void **collection, BOOL check);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfresh");
    release(collection);
    line("fresh", (DWORD)SLOT(factory, 38, THIRDFN)(factory, 0, &collection, 1));
    put_collection();
    put("dwfresh: done\r\n");
    ExitProcess(42);
}
