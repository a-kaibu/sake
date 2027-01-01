/* guest/datafile.c がデータとして読み込む、資源を持つ DLL。 */
#include "win.h"

BOOL WINAPI DllMain(HANDLE module, DWORD reason, void *reserved) {
    (void)module;
    (void)reason;
    (void)reserved;
    return TRUE;
}

int data_marker(void) {
    return 7;
}
