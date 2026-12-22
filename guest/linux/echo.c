// 引数を空白で区切って書く (writev で一度に)。
#include "linux.h"

struct piece { const void *at; u32 len; };

int start(u32 *stack) {
    u32 count = stack[0];
    char **words = (char **)(stack + 1);
    struct piece pieces[64];
    u32 used = 0, total = 0;
    for (u32 i = 1; i < count && used + 3 < 64; i++) {
        if (i > 1) pieces[used++] = (struct piece){" ", 1};
        pieces[used++] = (struct piece){words[i], length(words[i])};
    }
    pieces[used++] = (struct piece){"\n", 1};
    for (u32 i = 0; i < used; i++) total += pieces[i].len;
    return call3(SYS_writev, 1, (u32)pieces, used) == (int)total ? 0 : 1;
}
