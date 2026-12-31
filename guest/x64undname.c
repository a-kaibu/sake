/* x64 の imagehlp の UnDecorateSymbolName (呼び出し規約と 64 bit の番地。広い範囲は guest/undname.c)。 */
#include "out.h"

IMPORT DWORD WINAPI UnDecorateSymbolName(const char *name, char *to, DWORD room, DWORD flags);

static char to[128];

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("a", UnDecorateSymbolName("?m@C@@UEBAXXZ", to, sizeof(to), 0));
    put(to);
    put("\r\n");
    line("n", UnDecorateSymbolName("?n@@3HA", to, sizeof(to), 0));
    put(to);
    put("\r\n");
    ExitProcess(0);
}
