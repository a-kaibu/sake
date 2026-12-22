/*
 * プロセスで初めて呼ぶ WICMapGuidToShortName が、最後のエラーを変えるかの測定。初めは名前のある GUID、後は名前の無い GUID。
 */
#include "wicmeta.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *TO_NAME)(const GUID *, DWORD, WCHAR *, DWORD *);

void entry(void) {
    static const GUID png = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};
    TO_NAME to_name = (TO_NAME)GetProcAddress(LoadLibraryA("windowscodecs.dll"), "WICMapGuidToShortName");
    WCHAR name[32];
    DWORD count, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 4; i++) {
        SetLastError(MARK);
        show("name", to_name(i % 2 ? &formats[F_BGRA].guid : &png, 32, name, &count));
    }
    ExitProcess(42);
}
