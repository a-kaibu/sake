/*
 * 初期化の関数 (DllMain) の途中で他のスレッドを動かす DLL (plughold.dll)。guest/loaderlock.c が資源から書き出して読み込む。
 * 初めの知らせで、guest/loaderlock.c が GetModuleHandleA(NULL) の export から渡す関数 loaderlock_held を呼ぶ。
 */
#include "win.h"

typedef void *HINSTANCE;
IMPORT HINSTANCE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    (void)reserved;
    if (reason == 1) {
        ((void (*)(void))GetProcAddress(GetModuleHandleA(NULL), "loaderlock_held"))();
    }
    return TRUE;
}

DWORD plug_hold(void) {
    return 1;
}
