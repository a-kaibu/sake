/*
 * COM を使わずに WIC の工場を作って絵を扱った後に読み込まれている DLL。windowscodecs を名前で読み込み、WICCreateImagingFactory_Proxy で作る。
 * ole32 を取り込まないので、WIC が自分で読み込む DLL だけが見える。行の読み方は guest/wicmods.h。
 */
#include "wic.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

enum { MADE, FIRST_ACT };
#define FACTORIES "factory"
#define RELEASES(which) 0
#define ENDING "wicdeeds: end\r\n"

static HRESULT made_factory(DWORD which, void **object) {
    (void)which;
    return ((HRESULT(WINAPI *)(DWORD, void **))GetProcAddress(LoadLibraryA("windowscodecs.dll"), "WICCreateImagingFactory_Proxy"))(0x236, object);
}

static void finish(void) {
}

#include "wicmods.h"
