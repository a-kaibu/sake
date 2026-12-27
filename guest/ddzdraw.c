/*
 * Direct3D 7 のソフトウェアの装置 (RGB Emulation と MMX Emulation) ごと、列挙される深度の形式ごとの深度テストの細かさ、深度の面に残るバイト、ステンシルの比較と操作。
 *
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。描画先と深度の面だけを作り、面の間の転送はしない。
 */
#include "ddzdraw.h"

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzdraw: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    kind("rgb", dd, d3d, &GUID_RGB, 0x800u);
    kind("mmx", dd, d3d, &GUID_MMX, 0x800u);
    put("ddzdraw: exit\r\n");
    ExitProcess(42);
}
