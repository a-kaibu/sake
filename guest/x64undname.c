/* x64 の imagehlp の UnDecorateSymbolName・W (呼び出し規約と 64 bit の番地。広い範囲は guest/undname.c)。 */
#include "out.h"

IMPORT DWORD WINAPI UnDecorateSymbolName(const char *name, char *to, DWORD room, DWORD flags);
IMPORT DWORD WINAPI UnDecorateSymbolNameW(const unsigned short *name, unsigned short *to, DWORD room, DWORD flags);

static char to[128];
static unsigned short wide_to[128];

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("a", UnDecorateSymbolName("?m@C@@UEBAXXZ", to, sizeof(to), 0));
    put(to);
    put("\r\n");
    static const unsigned short name[] = {'?', 'n', '@', '@', '3', 'H', 'A', 0};
    DWORD written = UnDecorateSymbolNameW(name, wide_to, 128, 0);
    line("w", written);
    for (DWORD i = 0; i < written; i++) {
        to[i] = (char)wide_to[i];
    }
    to[written] = 0;
    put(to);
    put("\r\n");
    ExitProcess(0);
}
