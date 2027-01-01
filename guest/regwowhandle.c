/* HKCU の下の開いた取っ手を親にした RegCreateKeyExA・RegOpenKeyExA の KEY_WOW64_64KEY・KEY_WOW64_32KEY。 */
#include "out.h"

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define WOW64_64 0x100u
#define WOW64_32 0x200u
#define ROOT "Software\\sake-regwow2"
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

static HANDLE create(const char *label, HANDLE under, const char *name, DWORD access) {
    HANDLE key = SENTINEL;
    DWORD disposition = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExA(under, name, 0, 0, 0, access, 0, &key, &disposition);
    put(label);
    number("answer", (DWORD)result);
    number("disposition", disposition);
    number("handle", handle_kind(key));
    put("\r\n");
    return handle_kind(key) == 1 ? key : 0;
}

static void open(const char *label, HANDLE under, const char *name, DWORD access) {
    HANDLE key = SENTINEL;
    LONG result = RegOpenKeyExA(under, name, 0, access, &key);
    put(label);
    number("answer", (DWORD)result);
    number("handle", handle_kind(key));
    put("\r\n");
    if (handle_kind(key) == 1) {
        RegCloseKey(key);
    }
}

void entry(void) {
    HANDLE root, sub;
    out = GetStdHandle((DWORD)-11);
    root = create("root", HKCU, ROOT, KEY_ALL);
    sub = create("under.wide", root, "wide", KEY_ALL | WOW64_64);
    RegCloseKey(create("under.narrow", root, "narrow", KEY_ALL | WOW64_32));
    create("under.both", root, "both", KEY_ALL | WOW64_64 | WOW64_32);
    open("open.wide-as-narrow", root, "wide", KEY_ALL | WOW64_32);
    open("open.narrow-as-wide", root, "narrow", KEY_ALL | WOW64_64);
    open("open.both", root, "wide", KEY_ALL | WOW64_64 | WOW64_32);
    open("open.empty-as-wide", root, "", KEY_ALL | WOW64_64);
    RegCloseKey(sub);

    RegDeleteKeyA(HKCU, ROOT "\\wide");
    RegDeleteKeyA(HKCU, ROOT "\\narrow");
    RegDeleteKeyA(HKCU, ROOT "\\both");
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regwowhandle: end\r\n");
    ExitProcess(42);
}
