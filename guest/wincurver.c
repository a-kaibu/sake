/*
 * HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion の値 (advapi32 の RegOpenKeyExA・RegQueryValueExA)。体験版
 * c02c の Inno Setup の子は、このキーを access の指定なしと KEY_WOW64_64KEY つきで開き、ProgramFilesDir と CommonFilesDir を読む。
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
#define KEY_WOW64_64KEY 0x100u
#define KEY_WOW64_32KEY 0x200u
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
    static const char digits[] = "0123456789abcdef";
    unsigned char data[BIG];
    DWORD type = 0x55u;
    DWORD size = 0x55u;
    DWORD i;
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
    for (i = 0; i < BIG; i++) {
        data[i] = 0xCC;
    }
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
    /* 入れ物の書かれた所 (後ろに残る UTF-16 も) を 0xCC の続く手前まで 16 進で書く。 */
    put(" data=");
    for (i = 0; i < BIG && (data[i] != 0xCC || i < 2); i++) {
        char pair[3];
        pair[0] = digits[data[i] >> 4];
        pair[1] = digits[data[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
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
        put(" name.chars=");
        put_hex(name_size);
        put(" name=[");
        put(name);
        put("] text=[");
        put(type == 1 || type == 2 ? (const char *)data : "");
        put("]\r\n");
    }
}

/* 値を名前で問い、全てを並べて、閉じる。 */
static void values(HKEY key) {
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
}

/* 中身が機械の種類で違う値は、答えと種類と大きさだけを書く。 */
static void kind_and_size(HKEY key, const char *name) {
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
}

/* Windows を入れた人と会社の名前 (Inno Setup の子が既定の名前に使う)。 */
static void owner(HKEY key) {
    query(key, "RegisteredOwner");
    query(key, "RegisteredOrganization");
    kind_and_size(key, "InstallationType");
    put("close=");
    put_hex(RegCloseKey(key));
    put("\r\n");
}

static void open_only(const char *label, HKEY key, const char *name, DWORD access) {
    HKEY got = open(label, key, name, access);
    if (got != NULL) {
        RegCloseKey(got);
    }
}

void entry(void) {
    static const char current[] = "Software\\Microsoft\\Windows\\CurrentVersion";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wincurver: start\r\n");
    values(open("query", HKLM, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion", KEY_QUERY_VALUE));
    values(open("view64", HKLM, current, KEY_QUERY_VALUE | KEY_WOW64_64KEY));
    values(open("view32", HKLM, current, KEY_QUERY_VALUE | KEY_WOW64_32KEY));
    open_only("read", HKLM, current, KEY_READ);
    open_only("windows", HKLM, "Software\\Microsoft\\Windows", KEY_READ);
    open_only("windows_nt", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_READ);
    owner(open("windows_nt.query", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_QUERY_VALUE));
    owner(open("windows_nt64.query", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_QUERY_VALUE | KEY_WOW64_64KEY));
    open_only("windows_nt64", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_READ | KEY_WOW64_64KEY);
    open_only("windows_nt32", HKLM, "Software\\Microsoft\\Windows NT\\CurrentVersion", KEY_READ | KEY_WOW64_32KEY);
    open_only("missing32", HKLM, "Software\\SakeMissingVendor", KEY_READ | KEY_WOW64_32KEY);
    open_only("both", HKLM, current, KEY_READ | KEY_WOW64_64KEY | KEY_WOW64_32KEY);
    put("wincurver: end\r\n");
    ExitProcess(42);
}
