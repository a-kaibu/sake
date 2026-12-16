/* Neutral, import-free image for the native module-address observation. */
#include "win.h"

BOOL WINAPI DllMain(HANDLE module, DWORD reason, LPVOID reserved) {
    (void)module;
    (void)reason;
    (void)reserved;
    return TRUE;
}

DWORD marker(void) {
    return 0x4d4f444cu;
}
