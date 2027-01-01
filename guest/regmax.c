/*
 * RegQueryInfoKey の「最大の長さ」が、値や副キーを縮めたり消したりした後にどうなるか。
 * 同じキーを開いたままの取っ手、後から開いた取っ手、全てを閉じてから開いた取っ手で読み比べる。
 */
#include "out.h"

typedef const unsigned short *WSTR;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegQueryInfoKeyA(HANDLE key, char *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegDeleteValueA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define ROOT "Software\\sake-regmax"

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void information(const char *label, HANDLE key) {
    DWORD keys = 0, max_key = 0, values = 0, max_name = 0, max_data = 0;
    LONG result = RegQueryInfoKeyA(key, 0, 0, 0, &keys, &max_key, 0, &values, &max_name, &max_data, 0, 0);
    put(label);
    number("answer", (DWORD)result);
    number("keys", keys);
    number("max_key", max_key);
    number("values", values);
    number("max_name", max_name);
    number("max_data", max_data);
    put("\r\n");
}

static HANDLE open(void) {
    HANDLE key = 0;
    RegOpenKeyExA(HKCU, ROOT, 0, KEY_ALL, &key);
    return key;
}

static HANDLE create(const char *name) {
    HANDLE key = 0;
    RegCreateKeyExA(HKCU, name, 0, 0, 0, KEY_ALL, 0, &key, 0);
    return key;
}

static void set(HANDLE key, const char *name, DWORD size) {
    static const unsigned char bytes[64] = {0};
    RegSetValueExA(key, name, 0, 3, bytes, size);
}

void entry(void) {
    HANDLE key, other, child;
    out = GetStdHandle((DWORD)-11);
    key = create(ROOT);
    information("empty", key);

    set(key, "a-rather-long-value-name", 40);
    set(key, "b", 4);
    information("set", key);
    set(key, "a-rather-long-value-name", 2);
    information("shrunk", key);
    other = open();
    information("shrunk.other", other);
    RegDeleteValueA(key, "a-rather-long-value-name");
    information("deleted", key);
    information("deleted.other", other);
    RegCloseKey(other);
    RegCloseKey(key);
    key = open();
    information("deleted.reopened", key);
    RegDeleteValueA(key, "b");
    information("no-values", key);
    set(key, "c", 8);
    information("after-none", key);

    child = create(ROOT "\\a-rather-long-subkey-name");
    RegCloseKey(child);
    child = create(ROOT "\\s");
    RegCloseKey(child);
    information("children", key);
    RegDeleteKeyA(key, "a-rather-long-subkey-name");
    information("child-deleted", key);
    RegCloseKey(key);
    key = open();
    information("child-deleted.reopened", key);
    RegDeleteKeyA(key, "s");
    information("no-children", key);

    RegCloseKey(key);
    RegDeleteKeyA(HKCU, ROOT);
    key = create(ROOT);
    information("recreated", key);
    RegCloseKey(key);
    RegDeleteKeyA(HKCU, ROOT);
    put("regmax: end\r\n");
    ExitProcess(42);
}
