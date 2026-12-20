/*
 * 区切りの形の変わったキーの名前を RegOpenKeyExA で開く縦断シナリオ (advapi32)。体験版 (ShiinaRio、0b71) は
 * RegOpenKeyExA(HKEY_CURRENT_USER, "\System") で始まる名前を開く。
 *
 * - open.<名前>: RegOpenKeyExA の答えと、出力のハンドルが NULL か・手を付けないか・渡したキーと同じか・他か (閉じた答え)。
 *   先頭の `\`、終わりの `\`、続いた `\\`、`\` だけの名前を HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE で開く。
 *
 * 各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned long LSTATUS;
typedef HANDLE HKEY;

IMPORT LSTATUS WINAPI RegOpenKeyExA(HKEY key, LPCSTR name, DWORD options, DWORD access, HKEY *result);
IMPORT LSTATUS WINAPI RegCloseKey(HKEY key);

#define MARK 1234u
#define HKCU ((HKEY)(unsigned int)0x80000001u)
#define HKLM ((HKEY)(unsigned int)0x80000002u)
#define KEY_READ 0x20019u
#define SENTINEL ((HKEY)(unsigned int)0x12345678u)

static void open(const char *label, HKEY key, LPCSTR name) {
    HKEY result = SENTINEL;
    LSTATUS status;
    SetLastError(MARK);
    status = RegOpenKeyExA(key, name, 0, KEY_READ, &result);
    put("open.");
    put(label);
    put("=");
    put_hex(status);
    put(" error=");
    put_hex(GetLastError());
    put(" out=");
    put(result == NULL ? "null" : result == SENTINEL ? "untouched" : result == key ? "same" : "other");
    if (result != NULL && result != SENTINEL && result != key) {
        put(" close=");
        put_hex(RegCloseKey(result));
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regslash: start\r\n");
    open("user.lead_software", HKCU, "\\Software");
    open("user.lead_system", HKCU, "\\System");
    open("user.lead_missing", HKCU, "\\SakeMissingVendor");
    open("user.trail_software", HKCU, "Software\\");
    open("user.double", HKCU, "Software\\\\Microsoft");
    open("user.slash_only", HKCU, "\\");
    open("user.two_slashes", HKCU, "\\\\");
    open("machine.lead_software", HKLM, "\\Software");
    open("machine.lead_deep", HKLM, "\\Software\\Microsoft");
    open("machine.trail_deep", HKLM, "Software\\Microsoft\\");
    open("machine.double", HKLM, "Software\\\\Microsoft");
    open("machine.slash_only", HKLM, "\\");
    put("regslash: exit\r\n");
    ExitProcess(42);
}
