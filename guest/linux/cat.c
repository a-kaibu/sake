// 標準入力を標準出力へ写す。
#include "linux.h"

static char buffer[8192];

int start(word *stack) {
    (void)stack;
    for (;;) {
        sword got = call3(SYS_read, 0, (word)buffer, sizeof buffer);
        if (got < 0) return 1;
        if (got == 0) return 0;
        put(buffer, (word)got);
    }
}
