/* Kikizake の既存の buffered LoadStringW の記録と比較するための i686 PE。
 * 先頭・末尾の番兵も検査し、標準出力には固定の 16 進値だけを書く。
 * 引数 z / n / m は Sake が拒む引数の試験だけ。実機で測るときは引数なし。 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringW(HANDLE module, DWORD id, unsigned short *buffer, int capacity);

#define LAST_ERROR_MARK 0xDEADu
#define CAP 64
#define CANARY 0xA55Au

static unsigned short words[CAP + 2];

static void put_word(unsigned short unit) {
    const char digits[] = "0123456789abcdef";
    char text[5];
    int i;
    for (i = 0; i < 4; ++i)
        text[i] = digits[(unit >> (12 - 4 * i)) & 15];
    text[4] = 0;
    put(text);
}

static void observe(HANDLE module, DWORD id, int capacity) {
    int i, copied;
    DWORD error;
    for (i = 0; i < CAP + 2; ++i)
        words[i] = CANARY;
    SetLastError(LAST_ERROR_MARK);
    copied = LoadStringW(module, id, words + 1, capacity);
    error = GetLastError();
    if (copied < 0 || copied >= capacity || words[copied + 1] != 0 || words[0] != CANARY)
        ExitProcess(43);
    for (i = copied + 2; i < CAP + 2; ++i)
        if (words[i] != CANARY)
            ExitProcess(44);
    put_hex(id);
    put(" ");
    put_hex((DWORD)capacity);
    put(" ");
    put_hex((DWORD)copied);
    put(" ");
    put_hex(error);
    put(" ");
    for (i = 0; i <= copied; ++i)
        put_word(words[i + 1]);
    put("\r\n");
}

void entry(void) {
    HANDLE exe = GetModuleHandleA(NULL);
    const char *cmd = GetCommandLineA();
    DWORD nchars = length(cmd);
    if (nchars >= 2 && cmd[nchars - 2] == ' ') {
        switch (cmd[nchars - 1]) {
            case 'z': LoadStringW(exe, 1, words + 1, 0); ExitProcess(45); break;
            case 'n': LoadStringW(exe, 1, words + 1, -1); ExitProcess(46); break;
            case 'm': LoadStringW(exe, 33, words + 1, CAP); ExitProcess(47); break;
        }
    }
    if (exe == NULL)
        ExitProcess(48);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    observe(exe, 1, CAP);
    observe(exe, 1, 3);
    observe(exe, 1, 1);
    observe(exe, 2, CAP);
    observe(exe, 2, 4);
    observe(exe, 3, CAP);
    observe(exe, 4, CAP);
    observe(exe, 17, CAP);
    observe(exe, 100, 10);
    observe(exe, 9999, CAP);
    // NULL のモジュール (同じ文字列)。既存標本とは別に実機で確認する。
    observe(NULL, 1, CAP);
    ExitProcess(42);
}
