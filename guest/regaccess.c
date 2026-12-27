/*
 * HKEY_CURRENT_USER\Software\Microsoft\Accessibility の TextScaleFactor (Notepad++ が起動で読む) を問うゲスト。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *made);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, LPCSTR name, DWORD *reserved, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegGetValueW(HANDLE key, LPCWSTR subkey, LPCWSTR value, DWORD flags, DWORD *type, void *data, DWORD *size);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define USER ((HANDLE)(size_t)0x80000001u)
#define KEY_QUERY_VALUE 0x1u
#define RRF_RT_REG_DWORD 0x10u
#define UNSET 0xEEEEEEEEu

static const unsigned short SUBKEY[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', '\\', 'A', 'c', 'c', 'e', 's', 's', 'i', 'b', 'i', 'l', 'i', 't', 'y', 0};
static const unsigned short VALUE[] = {'T', 'e', 'x', 't', 'S', 'c', 'a', 'l', 'e', 'F', 'a', 'c', 't', 'o', 'r', 0};

void entry(void) {
    HANDLE key = NULL;
    DWORD type = UNSET, data = UNSET, size = sizeof data;
    LONG status;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regaccess: start\r\n");
    status = RegOpenKeyExA(USER, "Software\\Microsoft\\Accessibility", 0, KEY_QUERY_VALUE, &key);
    line("open", (DWORD)status);
    if (status == 0) {
        line("query", (DWORD)RegQueryValueExA(key, "TextScaleFactor", NULL, &type, &data, &size));
        line(" type", type);
        line(" data", data);
        line(" size", size);
        line("close", (DWORD)RegCloseKey(key));
    }
    type = UNSET;
    data = UNSET;
    size = sizeof data;
    line("get", (DWORD)RegGetValueW(USER, SUBKEY, VALUE, RRF_RT_REG_DWORD, &type, &data, &size));
    line(" type", type);
    line(" data", data);
    line(" size", size);
    put("regaccess: end\r\n");
    ExitProcess(42);
}
