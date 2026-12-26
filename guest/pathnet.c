/* PathIsNetworkPathA・W が真にする道筋。ネットワークドライブの無い機械で測る。 */
#include "out.h"

IMPORT BOOL WINAPI PathIsNetworkPathA(const char *path);
IMPORT BOOL WINAPI PathIsNetworkPathW(const unsigned short *path);

static const char *const paths[] = {
    "",
    "a",
    "a\\b",
    "\\",
    "\\a",
    "\\\\",
    "\\\\a",
    "\\\\a\\b",
    "\\\\a\\b\\c",
    "\\\\?",
    "\\\\?\\",
    "\\\\?\\C:",
    "\\\\?\\C:\\a",
    "\\\\?\\UNC\\",
    "\\\\?\\UNC\\a\\b",
    "\\\\?\\unc\\a\\b",
    "\\\\.\\pipe\\a",
    "//a/b",
    "\\/a",
    "C:",
    "C:\\",
    "C:\\a",
    "c:a",
    "Z:\\a",
    "1:\\",
    " \\\\a",
    "http://a/b",
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("null A", (DWORD)PathIsNetworkPathA(0));
    line("null W", (DWORD)PathIsNetworkPathW(0));
    for (DWORD i = 0; i < sizeof(paths) / sizeof(paths[0]); i++) {
        unsigned short wide[64];
        DWORD n = 0;
        for (; paths[i][n] != 0; n++) {
            wide[n] = (unsigned char)paths[i][n];
        }
        wide[n] = 0;
        put("[");
        put(paths[i]);
        put("] ");
        line("A", (DWORD)PathIsNetworkPathA(paths[i]));
        line("  W", (DWORD)PathIsNetworkPathW(wide));
    }
    ExitProcess(42);
}
