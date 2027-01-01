/*
 * RegCreateKeyExA の options (REG_OPTION_VOLATILE) とセキュリティ属性 (記述子は NULL)、RegOpenKeyExA の options。
 * 揮発のキーの下に作れるもの、開いた取っ手の受け継ぎの旗 (GetHandleInformation) も読む。
 */
#include "out.h"

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} ATTRIBUTES;
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, LPCSTR name, DWORD reserved, LPCSTR class_name, DWORD options, DWORD access, ATTRIBUTES *security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegCreateKeyA(HANDLE key, LPCSTR name, HANDLE *result);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, LPCSTR name, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegSetValueA(HANDLE key, LPCSTR name, DWORD type, LPCSTR data, DWORD size);
IMPORT BOOL WINAPI GetHandleInformation(HANDLE object, DWORD *flags);

#define HKCU ((HANDLE)0x80000001u)
#define KEY_ALL 0xF003Fu
#define ROOT "Software\\sake-regvol"

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

#define SENTINEL ((HANDLE)0x5a5a5a5au)
/* 0: NULL を書いた、1: 取っ手を書いた、2: 何も書いていない。 */
static DWORD handle_kind(HANDLE key) {
    return key == SENTINEL ? 2 : key != 0;
}

static HANDLE create(const char *label, HANDLE under, const char *name, DWORD reserved, DWORD options, ATTRIBUTES *security) {
    HANDLE key = SENTINEL;
    DWORD disposition = 0xeeeeeeeeu, flags = 0xeeeeeeeeu;
    LONG result = RegCreateKeyExA(under, name, reserved, 0, options, KEY_ALL, security, &key, &disposition);
    put(label);
    number("answer", (DWORD)result);
    number("disposition", disposition);
    number("handle", handle_kind(key));
    if (handle_kind(key) == 1) {
        GetHandleInformation(key, &flags);
    }
    number("flags", flags);
    put("\r\n");
    return handle_kind(key) == 1 ? key : 0;
}

static void open(const char *label, const char *name, DWORD options) {
    HANDLE key = 0;
    LONG result = RegOpenKeyExA(HKCU, name, options, KEY_ALL, &key);
    put(label);
    number("answer", (DWORD)result);
    number("handle", key != 0);
    put("\r\n");
    if (key != 0) {
        RegCloseKey(key);
    }
}

void entry(void) {
    ATTRIBUTES plain = {sizeof(ATTRIBUTES), 0, 0}, inherited = {sizeof(ATTRIBUTES), 0, 1}, short_one = {0, 0, 1};
    HANDLE root, volatile_key, other, kept;
    LONG result;
    out = GetStdHandle((DWORD)-11);

    root = create("root", HKCU, ROOT, 0, 0, 0);
    RegCloseKey(create("security", root, "plain", 0, 0, &plain));
    RegCloseKey(create("inherit", root, "inherit", 0, 0, &inherited));
    RegCloseKey(create("short", root, "short", 0, 0, &short_one));
    RegCloseKey(create("reserved", root, "reserved", 1, 0, 0));

    volatile_key = create("volatile", root, "volatile", 0, 1, 0);
    RegCloseKey(create("volatile.again", root, "volatile", 0, 0, 0));
    RegCloseKey(create("volatile.plain-child", volatile_key, "child", 0, 0, 0));
    RegCloseKey(create("volatile.plain-deep", root, "volatile\\a\\b", 0, 0, 0));
    RegCloseKey(create("volatile.volatile-child", volatile_key, "child", 0, 1, 0));
    RegCloseKey(create("volatile.existing-child", volatile_key, "child", 0, 0, 0));
    other = SENTINEL;
    result = RegCreateKeyA(volatile_key, "old", &other);
    put("volatile.create-old");
    number("answer", (DWORD)result);
    number("handle", handle_kind(other));
    put("\r\n");

    result = RegSetValueA(volatile_key, "set", 1, "a", 1);
    put("volatile.set-value-new-child");
    number("answer", (DWORD)result);
    put("\r\n");
    result = RegSetValueA(volatile_key, "child", 1, "a", 1);
    put("volatile.set-value-existing-child");
    number("answer", (DWORD)result);
    put("\r\n");

    kept = create("kept", root, "kept", 0, 0, 0);
    RegCloseKey(create("kept.as-volatile", root, "kept", 0, 1, 0));
    RegCloseKey(create("kept.child", kept, "child", 0, 0, 0));
    RegCloseKey(create("deep-volatile", root, "x\\y", 0, 1, 0));
    RegCloseKey(create("deep-volatile.parent-plain-child", root, "x\\z", 0, 0, 0));

    open("open.none", ROOT, 0);
    open("open.volatile-option", ROOT, 1);
    open("open.link-option", ROOT, 8);
    open("open.volatile-key", ROOT "\\volatile", 0);

    RegCloseKey(kept);
    RegCloseKey(volatile_key);
    RegDeleteKeyA(root, "plain");
    RegDeleteKeyA(root, "inherit");
    RegDeleteKeyA(root, "short");
    RegDeleteKeyA(root, "reserved");
    RegDeleteKeyA(root, "volatile\\child");
    RegDeleteKeyA(root, "volatile\\old");
    RegDeleteKeyA(root, "volatile\\set");
    RegDeleteKeyA(root, "volatile\\a\\b");
    RegDeleteKeyA(root, "volatile\\a");
    RegDeleteKeyA(root, "volatile");
    RegDeleteKeyA(root, "kept\\child");
    RegDeleteKeyA(root, "kept");
    RegDeleteKeyA(root, "x\\y");
    RegDeleteKeyA(root, "x\\z");
    RegDeleteKeyA(root, "x");
    RegCloseKey(root);
    RegDeleteKeyA(HKCU, ROOT);
    put("regvolatile: end\r\n");
    ExitProcess(42);
}
