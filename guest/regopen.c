/*
 * RegOpenKeyA と HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D の縦断シナリオ (advapi32)。古いゲームは
 * RegOpenKeyA で Direct3D のキーを開いて、値を読む。
 *
 * - open.<名前>: RegOpenKeyA の答えと、出力のハンドルが NULL か・渡したキーと同じか・他か (閉じた答え)。
 * - d3d.key.<i>: Direct3D のキーの子のキーの名前 (RegEnumKeyExA の順)。
 * - d3d.value.<i>: Direct3D のキーの値の名前・種類・大きさ (RegEnumValueA の順)。値の中身は機械ごとなので出さない。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long LSTATUS;
typedef HANDLE HKEY;

IMPORT LSTATUS WINAPI RegOpenKeyA(HKEY key, LPCSTR name, HKEY *result);
IMPORT LSTATUS WINAPI RegCloseKey(HKEY key);
IMPORT LSTATUS WINAPI RegEnumKeyExA(HKEY key, DWORD index, char *name, DWORD *size, DWORD *reserved, char *klass, DWORD *klass_size, void *time);
IMPORT LSTATUS WINAPI RegEnumValueA(HKEY key, DWORD index, char *name, DWORD *size, DWORD *reserved, DWORD *type, unsigned char *data, DWORD *data_size);

#define MARK 1234u
#define HKCU ((HKEY)(unsigned int)0x80000001u)
#define HKLM ((HKEY)(unsigned int)0x80000002u)
#define D3D "Software\\Microsoft\\Direct3D"
#define SENTINEL ((HKEY)(unsigned int)0x12345678u)

static HKEY open(const char *label, HKEY key, LPCSTR name, int close) {
    HKEY result = SENTINEL;
    LSTATUS status;
    SetLastError(MARK);
    status = RegOpenKeyA(key, name, &result);
    put("open.");
    put(label);
    put("=");
    put_hex(status);
    put(" error=");
    put_hex(GetLastError());
    put(" out=");
    put(result == NULL ? "null" : result == SENTINEL ? "untouched" : result == key ? "same" : "other");
    if (close && result != NULL && result != SENTINEL) {
        put(" close=");
        put_hex(RegCloseKey(result));
    }
    put("\r\n");
    return result;
}

void entry(void) {
    HKEY d3d;
    DWORD i;
    LSTATUS status;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("regopen: start\r\n");
    open("software", HKLM, "Software", 1);
    open("microsoft", HKLM, "Software\\Microsoft", 1);
    open("missing", HKLM, "Software\\SakeMissingVendor", 1);
    open("null_name", HKLM, NULL, 1);
    open("empty_name", HKLM, "", 1);
    open("user_null", HKCU, NULL, 1);
    open("bad_handle", (HKEY)(unsigned int)0x1230u, "Software", 1);
    d3d = open("d3d", HKLM, D3D, 0);
    if (d3d != NULL && d3d != SENTINEL) {
        for (i = 0; i < 64; i++) {
            char name[260];
            DWORD size = sizeof name;
            status = RegEnumKeyExA(d3d, i, name, &size, NULL, NULL, NULL, NULL);
            if (status != 0) {
                put("d3d.keys_end=");
                put_hex(status);
                put("\r\n");
                break;
            }
            put("d3d.key=");
            put(name);
            put("\r\n");
        }
        for (i = 0; i < 64; i++) {
            char name[260];
            DWORD size = sizeof name;
            DWORD type = 0;
            DWORD data_size = 0;
            status = RegEnumValueA(d3d, i, name, &size, NULL, &type, NULL, &data_size);
            if (status != 0) {
                put("d3d.values_end=");
                put_hex(status);
                put("\r\n");
                break;
            }
            put("d3d.value=");
            put(name);
            put(" type=");
            put_hex(type);
            put(" size=");
            put_hex(data_size);
            put("\r\n");
        }
        put("d3d.close=");
        put_hex(RegCloseKey(d3d));
        put("\r\n");
    }
    put("regopen: exit\r\n");
    ExitProcess(42);
}
