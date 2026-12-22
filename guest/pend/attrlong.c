/*
 * 長い名前の GetFileAttributesA と PathFileExistsA のゲスト。現在のディレクトリを `C:\Windows` にし、部分の長さ (255 字の前後) と
 * 完全な名前の長さ (MAX_PATH の前後) を変えた無い名前を調べる。`#<数>` は `a` をその数だけ並べた列。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR path);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR path);
IMPORT BOOL WINAPI PathFileExistsA(LPCSTR path);

#define MARK 1234u

static const char *const NAMES[] = {
    "C:\\#254", "C:\\#255", "C:\\#256", "#247", "#248", "#249", "#250", "#255", "#256", "#259", "C:\\Windows\\#247", "C:\\Windows\\#248", "..\\#255", "..\\#256", "C:#248", "C:#249",
    ".\\#200\\..\\#50", "#100\\#100\\#45", "#100\\#100\\#46", "#100\\#100\\#47", "#100\\#100\\#48", "\\#255", "\\#256", "#240\\", "#247\\", "#248\\",
};

static char name[600];

static void load(const char *from) {
    DWORD at = 0;
    while (*from != 0) {
        if (*from == '#') {
            DWORD count = 0;
            from++;
            while (*from >= '0' && *from <= '9') {
                count = count * 10u + (DWORD)(*from - '0');
                from++;
            }
            while (count != 0) {
                name[at] = 'a';
                at++;
                count--;
            }
        } else {
            name[at] = *from;
            at++;
            from++;
        }
    }
    name[at] = 0;
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("attrlong: start\r\n");
    SetCurrentDirectoryA("C:\\Windows");
    for (i = 0; i < sizeof(NAMES) / sizeof(NAMES[0]); i++) {
        DWORD answer;
        load(NAMES[i]);
        put(NAMES[i]);
        put(" attributes=");
        SetLastError(MARK);
        answer = GetFileAttributesA(name);
        put_hex(answer);
        put(" error=");
        put_hex(GetLastError());
        put(" exists=");
        SetLastError(MARK);
        answer = (DWORD)PathFileExistsA(name);
        put_hex(answer);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
    put("attrlong: end\r\n");
    ExitProcess(42);
}
