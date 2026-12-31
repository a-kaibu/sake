/* x64 の InternetCanonicalizeUrlA/W (呼び出し規約と 64 bit の番地。広い範囲は guest/canonurl.c)。 */
#include "out.h"

IMPORT BOOL WINAPI InternetCanonicalizeUrlA(const char *url, char *to, DWORD *length, DWORD flags);
IMPORT BOOL WINAPI InternetCanonicalizeUrlW(const unsigned short *url, unsigned short *to, DWORD *length, DWORD flags);

static char to[128];
static unsigned short wide_to[128];

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD count = sizeof(to);
    line("a", (DWORD)InternetCanonicalizeUrlA("HTTP://Host:80/a/./b/../c d", to, &count, 0));
    line("n", count);
    put(to);
    put("\r\n");
    static const unsigned short url[] = {'f', 'i', 'l', 'e', ':', '/', '/', '/', 'C', ':', '/', 'x', ' ', 'y', 0};
    count = sizeof(wide_to) / sizeof(wide_to[0]);
    line("w", (DWORD)InternetCanonicalizeUrlW(url, wide_to, &count, 0));
    line("n", count);
    for (DWORD i = 0; i < count; i++) {
        to[i] = (char)wide_to[i];
    }
    to[count] = 0;
    put(to);
    put("\r\n");
    ExitProcess(0);
}
