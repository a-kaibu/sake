/*
 * RegOpenKeyExA・W の空か NULL の名前 (予め決まったキーと開いたキー) と、RegCreateKeyExA の空の名前。
 * 返る取っ手が渡したものと同じか、新しく閉じるものか、受け継ぐ権利と disposition を読む。
 */
#include "out.h"

typedef const unsigned short *WSTR;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegCreateKeyExW(HANDLE key, WSTR name, DWORD reserved, WSTR class_name, DWORD options, DWORD access, LPVOID security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegOpenKeyExW(HANDLE key, WSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, LPCSTR name, DWORD reserved, DWORD type, const void *data, DWORD size);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);

#define HKCU ((HANDLE)0x80000001u)
#define HKLM ((HANDLE)0x80000002u)
#define KEY_ALL 0xF003Fu
#define KEY_READ 0x20019u
#define ROOT "Software\\sake-regempty"
#define SENTINEL ((HANDLE)0x5a5a5a5au)

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 0: NULL を書いた、1: 別の取っ手、2: 何も書いていない、3: 渡した取っ手と同じ。 */
static DWORD kind(HANDLE given, HANDLE key) {
    return key == SENTINEL ? 2 : key == 0 ? 0 : key == given ? 3 : 1;
}

static void report(const char *label, HANDLE given, LONG result, HANDLE key) {
    put(label);
    number("answer", (DWORD)result);
    number("handle", kind(given, key));
    if (kind(given, key) == 1) {
        static const unsigned char byte = 1;
        /* 予め決まったキーを開き直した取っ手には書かない (値が根のキーに残る)。 */
        if (given != HKCU && given != HKLM) {
            number("write", (DWORD)RegSetValueExA(key, "probe", 0, 3, &byte, 1));
        }
        number("close", (DWORD)RegCloseKey(key));
        number("again", (DWORD)RegCloseKey(key));
    }
    put("\r\n");
}

static void open(const char *label, HANDLE given, LPCSTR name, DWORD access) {
    HANDLE key = SENTINEL;
    LONG result = RegOpenKeyExA(given, name, 0, access, &key);
    report(label, given, result, key);
}

static void wide(const char *label, HANDLE given, WSTR name, DWORD access) {
    HANDLE key = SENTINEL;
    LONG result = RegOpenKeyExW(given, name, 0, access, &key);
    report(label, given, result, key);
}

static void create(const char *label, HANDLE given, LPCSTR name, DWORD access) {
    HANDLE key = SENTINEL;
    DWORD disposition = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExA(given, name, 0, 0, 0, access, 0, &key, &disposition);
    put(label);
    number("disposition", disposition);
    report("", given, result, key);
}

static void create_wide(const char *label, HANDLE given, WSTR name) {
    HANDLE key = SENTINEL;
    DWORD disposition = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExW(given, name, 0, 0, 0, KEY_ALL, 0, &key, &disposition);
    put(label);
    number("disposition", disposition);
    report("", given, result, key);
}

void entry(void) {
    static const unsigned short empty[1] = {0};
    HANDLE root = 0, reader = 0;
    DWORD disposition = 0;
    out = GetStdHandle((DWORD)-11);
    RegCreateKeyExA(HKCU, ROOT, 0, 0, 0, KEY_ALL, 0, &root, &disposition);
    RegOpenKeyExA(HKCU, ROOT, 0, KEY_READ, &reader);

    open("a.user-empty", HKCU, "", KEY_ALL);
    open("a.user-null", HKCU, 0, KEY_ALL);
    open("a.user-read", HKCU, "", KEY_READ);
    open("a.machine-empty", HKLM, "", KEY_READ);
    open("a.opened-empty", root, "", KEY_ALL);
    open("a.opened-null", root, 0, KEY_ALL);
    open("a.reader-more", reader, "", KEY_ALL);
    wide("w.user-empty", HKCU, empty, KEY_ALL);
    wide("w.user-null", HKCU, 0, KEY_ALL);
    wide("w.opened-empty", root, empty, KEY_ALL);
    wide("w.opened-null", root, 0, KEY_ALL);

    create("create.user-empty", HKCU, "", KEY_ALL);
    create("create.opened-empty", root, "", KEY_ALL);
    create("create.reader-empty", reader, "", KEY_ALL);
    create("create.opened-null", root, 0, KEY_ALL);
    create("create.user-null", HKCU, 0, KEY_ALL);
    create_wide("create.w.user-empty", HKCU, empty);
    create_wide("create.w.opened-empty", root, empty);
    create_wide("create.w.opened-null", root, 0);
    create_wide("create.w.user-null", HKCU, 0);

    RegCloseKey(reader);
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regempty: end\r\n");
    ExitProcess(42);
}
