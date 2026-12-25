/*
 * 入れていないアプリの、アンインストールの鍵を開くシナリオ (advapi32 の RegOpenKeyExA)。体験版 c02c の Inno Setup の子 trial.tmp は、前に
 * 入れたときの答えを読むために、HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE の Software\Microsoft\Windows\CurrentVersion\Uninstall の下の
 * 自分の鍵 ({番号}_is1) を KEY_QUERY_VALUE で開く。鍵は無い。
 */
#include "out.h"

typedef HANDLE HKEY;
typedef LONG LSTATUS;
IMPORT LSTATUS WINAPI RegOpenKeyExA(HKEY key, LPCSTR name, DWORD options, DWORD access, HKEY *result);

#define UNINSTALL "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\"
#define MARK 1234u

static void open(const char *title, DWORD root, const char *name) {
    HKEY result = (HKEY)0xAAAAAAAAu;
    LSTATUS status;
    DWORD error;
    SetLastError(MARK);
    status = RegOpenKeyExA((HKEY)root, name, 0, 1, &result);
    error = GetLastError();
    put(title);
    put(" status=");
    put_hex((DWORD)status);
    put(" error=");
    put_hex(error);
    put(" result=");
    put_hex((DWORD)result);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("unins: start\r\n");
    open("user.trial", 0x80000001u, UNINSTALL "{8F4943BD-4426-43D7-8138-0ADF8B51838A}_is1");
    open("machine.trial", 0x80000002u, UNINSTALL "{8F4943BD-4426-43D7-8138-0ADF8B51838A}_is1");
    open("machine.name", 0x80000002u, UNINSTALL "Sake trial_is1");
    open("machine.below", 0x80000002u, UNINSTALL "Sake trial_is1\\Below");
    put("unins: end\r\n");
    ExitProcess(42);
}
