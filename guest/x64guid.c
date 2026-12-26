/*
 * x64 のアプリが読む機械の識別子: HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Cryptography の値 MachineGuid を RegOpenKeyExA と
 * RegQueryValueExA で読む。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。値は機械ごとに違うので、形だけを書く。
 */
#include "out.h"

typedef void *HKEY;

IMPORT LONG WINAPI RegOpenKeyExA(HKEY key, const char *path, DWORD options, DWORD access, HKEY *result);
IMPORT LONG WINAPI RegQueryValueExA(HKEY key, const char *name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegCloseKey(HKEY key);

/* 8-4-4-4-12 の 16 進の形か。 */
static int shaped(const char *text) {
    int i;
    for (i = 0; i < 36; i++) {
        char c = text[i];
        if (i == 8 || i == 13 || i == 18 || i == 23) {
            if (c != '-') {
                return 0;
            }
        } else if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) {
            return 0;
        }
    }
    return text[36] == 0;
}

void entry(void) {
    HKEY key = NULL;
    char value[64] = {0};
    DWORD type = 0;
    DWORD size = sizeof(value);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("open", (DWORD)RegOpenKeyExA((HKEY)(unsigned long long)0xffffffff80000002ull, "SOFTWARE\\Microsoft\\Cryptography", 0, 0x20019, &key));
    line("query", (DWORD)RegQueryValueExA(key, "MachineGuid", NULL, &type, value, &size));
    line("type", type);
    line("size", size);
    line("shaped", (DWORD)shaped(value));
    line("close", (DWORD)RegCloseKey(key));
    /* SYSTEM は二つの見え方で一つ。 */
    line("system", (DWORD)RegOpenKeyExA((HKEY)(unsigned long long)0xffffffff80000002ull, "SYSTEM\\CurrentControlSet\\Control\\Session Manager", 0, 0x20019, &key));
    line("close", (DWORD)RegCloseKey(key));
    ExitProcess(42);
}
