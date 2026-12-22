/*
 * dsound.dll の序数の縦断シナリオ (kernel32 の GetProcAddress)。古い体験版は DirectSoundCreate (113f) と DirectSoundCreate8 (f5b8) を序数だけで
 * import する。名前と序数が同じ関数を指すことを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

void entry(void) {
    HANDLE dsound;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsoundord: start\r\n");
    dsound = LoadLibraryA("dsound.dll");
    line("loaded", dsound != NULL);
    line("ordinal1_is_create", GetProcAddress(dsound, (LPCSTR)1) == GetProcAddress(dsound, "DirectSoundCreate"));
    line("ordinal2_is_enumerate", GetProcAddress(dsound, (LPCSTR)2) == GetProcAddress(dsound, "DirectSoundEnumerateA"));
    line("ordinal11_is_create8", GetProcAddress(dsound, (LPCSTR)11) == GetProcAddress(dsound, "DirectSoundCreate8"));
    put("dsoundord: end\r\n");
    ExitProcess(42);
}
