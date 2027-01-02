/* guest/imageview.c が像として写像する DLL。再配置する番地を .text・.rdata・.data に一つずつ以上持つ。 */
#include "win.h"

BOOL WINAPI DllMain(HANDLE module, DWORD reason, void *reserved) {
    (void)module;
    (void)reason;
    (void)reserved;
    return TRUE;
}

static volatile int target = 5;
volatile int *volatile data_pointer = &target;
volatile int *const volatile fixed_pointer = &target;

int read_target(void) {
    return *data_pointer + *fixed_pointer;
}
