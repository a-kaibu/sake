/* 大きさ -1 と、読めないソースの前処理。引数の数字は場合の番号。 */
#include "d3dpre.h"
IMPORT const char *WINAPI GetCommandLineA(void);
void entry(void) {
    const char *line = GetCommandLineA(); DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    k = (DWORD)(line[length(line) - 1] - '0');
    hex(k); flush();
    if (k == 1) preprocess("abc", 0xFFFFFFFF, "C:\\n", NULL, NULL, 3);
    if (k == 2) preprocess("abc", 0x7FFFFFFF, "C:\\n", NULL, NULL, 3);
    if (k == 3) preprocess("abc", 0x7FFFFFFF, "C:\\n", NULL, NULL, 2);
    if (k == 4) preprocess("abc", 0xFFFFFFFE, "C:\\n", NULL, NULL, 3);
    if (k == 5) preprocess((const char *)16, 4, "C:\\n", NULL, NULL, 3);
    if (k == 6) preprocess((const char *)16, 0, "C:\\n", NULL, NULL, 3);
    if (k == 7) preprocess("abc", 0, "C:\\n", NULL, NULL, 3);
    if (k == 8) preprocess("abc", 3, (const char *)16, NULL, NULL, 3);
    if (k == 9) preprocess("abc", 3, "C:\\n", (void *)16, NULL, 3);
    flush();
    ExitProcess(42);
}
