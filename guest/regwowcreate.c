/* RegCreateKeyExA の KEY_WOW64_64KEY・KEY_WOW64_32KEY。HKCU はどちらの見え方も同じキーで、両方の印は選べない。 */
#include "out.h"

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define WOW64_64 0x100u
#define WOW64_32 0x200u
#define ROOT "Software\\sake-regwow"
#define SENTINEL ((HANDLE)0x5a5a5a5au)

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 0: NULL を書いた、1: 取っ手を書いた、2: 何も書いていない。 */
static DWORD handle_kind(HANDLE key) {
    return key == SENTINEL ? 2 : key != 0;
}

static void create(const char *label, const char *name, DWORD access) {
    HANDLE key = SENTINEL;
    DWORD disposition = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExA(HKCU, name, 0, 0, 0, access, 0, &key, &disposition);
    put(label);
    number("answer", (DWORD)result);
    number("disposition", disposition);
    number("handle", handle_kind(key));
    put("\r\n");
    if (handle_kind(key) == 1) {
        RegCloseKey(key);
    }
}

static void open(const char *label, const char *name, DWORD access) {
    HANDLE key = SENTINEL;
    LONG result = RegOpenKeyExA(HKCU, name, 0, access, &key);
    put(label);
    number("answer", (DWORD)result);
    number("handle", handle_kind(key));
    put("\r\n");
    if (handle_kind(key) == 1) {
        RegCloseKey(key);
    }
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    create("root", ROOT, KEY_ALL);
    create("wide", ROOT "\\wide", KEY_ALL | WOW64_64);
    create("narrow", ROOT "\\narrow", KEY_ALL | WOW64_32);
    create("both", ROOT "\\both", KEY_ALL | WOW64_64 | WOW64_32);
    open("seen.wide-as-narrow", ROOT "\\wide", KEY_ALL | WOW64_32);
    open("seen.narrow-as-wide", ROOT "\\narrow", KEY_ALL | WOW64_64);
    open("seen.narrow-plain", ROOT "\\narrow", KEY_ALL);
    open("seen.both", ROOT "\\both", KEY_ALL);
    create("again.wide", ROOT "\\narrow", KEY_ALL | WOW64_64);

    RegDeleteKeyA(HKCU, ROOT "\\wide");
    RegDeleteKeyA(HKCU, ROOT "\\narrow");
    RegDeleteKeyA(HKCU, ROOT "\\both");
    RegDeleteKeyA(HKCU, ROOT);
    put("regwowcreate: end\r\n");
    ExitProcess(42);
}
