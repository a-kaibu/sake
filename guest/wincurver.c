/*
 * HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion の値 (advapi32 の RegOpenKeyExA・RegQueryValueExA)。体験版
 * c02c の Inno Setup の子は、32 ビットの見え方でこのキーを開き、ProgramFilesDir と CommonFilesDir を読む。
 *
 * キーを開く答えと、値ごとの戻り値・種類・大きさ (受け取り先 NULL と、足りる入れ物) と中身を書く。無い値も問う。値の全てを
 * RegEnumValueA で番号の順に並べる。子のキーは
 * 開けるかだけを書く (中身は機械ごとに違う)。呼ぶ前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned long LSTATUS;
typedef HANDLE HKEY;

IMPORT LSTATUS WINAPI RegOpenKeyExA(HKEY key, LPCSTR name, DWORD options, DWORD access, HKEY *result);
IMPORT LSTATUS WINAPI RegQueryValueExA(HKEY key, LPCSTR name, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *size);
IMPORT LSTATUS WINAPI RegEnumValueA(HKEY key, DWORD index, char *name, DWORD *name_size, DWORD *reserved, DWORD *type, unsigned char *data,
                                    DWORD *size);
IMPORT LSTATUS WINAPI RegCloseKey(HKEY key);

#define MARK 1234u
#define KEY_QUERY_VALUE 1u
#define KEY_READ 0x20019u
#define HKLM ((HKEY)(unsigned int)0x80000002u)
#define BIG 300u

static HKEY open(const char *label, HKEY key, const char *name, DWORD access) {
    HKEY got = NULL;
    LSTATUS status;
    SetLastError(MARK);
    status = RegOpenKeyExA(key, name, 0, access, &got);
    put("open.");
    put(label);
    put("=");
    put_hex(status);
    put(" error=");
    put_hex(GetLastError());
    put(got == NULL ? " null\r\n" : " key\r\n");
    return got;
}

static void query(HKEY key, const char *name) {
    unsigned char data[BIG];
    DWORD type = 0x55u;
    DWORD size = 0x55u;
    LSTATUS status;
    SetLastError(MARK);
    status = RegQueryValueExA(key, name, NULL, &type, NULL, &size);
    put(name);
    put(".size=");
    put_hex(status);
    put(" error=");
    put_hex(GetLastError());
    put(" type=");
    put_hex(type);
    put(" bytes=");
    put_hex(size);
    put("\r\n");
    type = 0x55u;
    size = BIG;
    data[0] = 0;
    SetLastError(MARK);
    status = RegQueryValueExA(key, name, NULL, &type, data, &size);
    put(name);
    put("=");
    put_hex(status);
    put(" error=");
    put_hex(GetLastError());
    put(" type=");
    put_hex(type);
    put(" bytes=");
    put_hex(size);
    put(" text=[");
    put((const char *)data);
    put("]\r\n");
}

/* 全ての値を番号の順に書く。 */
static void every(HKEY key) {
    DWORD index;
    for (index = 0; index < 64; index++) {
        char name[BIG];
        unsigned char data[BIG];
        DWORD name_size = BIG;
        DWORD type = 0x55u;
        DWORD size = BIG;
        LSTATUS status;
        name[0] = 0;
        data[0] = 0;
        SetLastError(MARK);
        status = RegEnumValueA(key, index, name, &name_size, NULL, &type, data, &size);
        put("enum.");
        put_hex(index);
        put("=");
        put_hex(status);
        put(" error=");
        put_hex(GetLastError());
        if (status != 0) {
            put("\r\n");
            break;
        }
        put(" type=");
        put_hex(type);
        put(" bytes=");
        put_hex(size);
        put(" name=[");
        put(name);
        put("] text=[");
        put(type == 1 || type == 2 ? (const char *)data : "");
        put("]\r\n");
    }
}

void entry(void) {
    HKEY key;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wincurver: start\r\n");
    key = open("query", HKLM, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion", KEY_QUERY_VALUE);
    query(key, "ProgramFilesDir");
    query(key, "CommonFilesDir");
    query(key, "ProgramFilesDir (x86)");
    query(key, "CommonFilesDir (x86)");
    query(key, "ProgramW6432Dir");
    query(key, "CommonW6432Dir");
    query(key, "ProgramFilesPath");
    query(key, "MediaPathUnexpanded");
    query(key, "SakeMissingValue");
    every(key);
    put("close=");
    put_hex(RegCloseKey(key));
    put("\r\n");
    key = open("read", HKLM, "Software\\Microsoft\\Windows\\CurrentVersion", KEY_READ);
    RegCloseKey(key);
    key = open("windows", HKLM, "Software\\Microsoft\\Windows", KEY_READ);
    RegCloseKey(key);
    key = open("windows_nt", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_READ);
    RegCloseKey(key);
    put("wincurver: end\r\n");
    ExitProcess(42);
}
