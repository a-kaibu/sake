/*
 * 登録していないクラスの名前への GetClassInfoW・GetClassInfoExW・GetClassInfoA。7-Zip File Manager は自分のパネルの
 * 状態の欄のクラスを登録する前に GetClassInfoW で尋ねる。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT BOOL WINAPI GetClassInfoW(HANDLE instance, const unsigned short *name, void *wc);
IMPORT BOOL WINAPI GetClassInfoExW(HANDLE instance, const unsigned short *name, void *wc);
IMPORT BOOL WINAPI GetClassInfoA(HANDLE instance, const char *name, void *wc);

#define MARK 0x1234

static DWORD buffer[12];

static void fill(void) {
    DWORD i;
    for (i = 0; i < 12; i++) {
        buffer[i] = 0xEEEEEEEE;
    }
    buffer[0] = 48;
    SetLastError(MARK);
}

static void note(const char *label, BOOL got) {
    DWORD error = GetLastError();
    DWORD changed = 0;
    DWORD i;
    for (i = 1; i < 12; i++) {
        changed += buffer[i] != 0xEEEEEEEE;
    }
    put(label);
    put(" got=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" changed=");
    put_hex(changed);
    put(" first=");
    put_hex(buffer[0]);
    put("\r\n");
}

void entry(void) {
    HANDLE instance = GetModuleHandleA(NULL);
    DWORD round;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("noclass: start\r\n");
    for (round = 0; round < 2; round++) {
        fill();
        note("w", GetClassInfoW(instance, L"7-Zip::PanelStatus", buffer));
        fill();
        note("exw", GetClassInfoExW(instance, L"7-Zip::PanelStatus", buffer));
        fill();
        note("a", GetClassInfoA(instance, "7-Zip::PanelStatus", buffer));
    }
    put("noclass: end\r\n");
    ExitProcess(42);
}
