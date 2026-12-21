/*
 * 実行中に読み込む DLL (plugside.dll)。plugwide.dll が plugtop.dll の次に import する。guest/loadplug.c が資源から
 * 書き出して読み込む。スレッドの初めの知らせは書かない: Windows のローダは import する DLL のファイルを並べて読むので、plugbase.dll と
 * plugside.dll のどちらを先に置くか (スレッドの初めの知らせの順) が動かすたびに変わる。
 */
#include "plug.h"

DWORD plug_side(void) {
    return 0x51DEu;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    if (reason != 2) {
        notice("plugside", reason, reserved, 0x7373u);
    }
    return TRUE;
}
