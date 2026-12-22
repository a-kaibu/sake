// 標準入力を標準出力へ写す。
#include "linux.h"

static char buffer[8192];

int start(u32 *stack) {
    (void)stack;
    for (;;) {
        int got = call3(SYS_read, 0, (u32)buffer, sizeof buffer);
        if (got < 0) return 1;
        if (got == 0) return 0;
        put(buffer, (u32)got);
    }
}
