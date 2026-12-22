/*
 * 特別なフォルダーの ITEMIDLIST の縦断シナリオ (shell32 の SHGetSpecialFolderLocation・SHGetPathFromIDListA)。古い
 * ゲームは CSIDL_PERSONAL の ITEMIDLIST を受け取り、SHGetPathFromIDListA で道筋にしてから SHGetMalloc の IMalloc::Free で
 * 返す。
 *
 * - <名前>.hr: SHGetSpecialFolderLocation の HRESULT・最後のエラー・ITEMIDLIST が NULL か。
 * - <名前>.idl: 項目の数・IMalloc::GetSize が全体の大きさ (終わりの 0 の 2 バイトを含む) 以上か・DidAlloc。全体の
 *   大きさは項目の中身が利用者の名前を含むので出さない。
 * - <名前>.path: SHGetPathFromIDListA の答え・最後のエラーと、道筋の形 (C:\Users\ で始まり、決まった名前で終わる。
 *   利用者の名前は機械ごとなので出さない)。
 *
 * 各行の前に最後のエラーを 0x1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct Malloc Malloc;
typedef struct {
    LONG(WINAPI *query_interface)(Malloc *self, const void *iid, void **out);
    DWORD(WINAPI *add_ref)(Malloc *self);
    DWORD(WINAPI *release)(Malloc *self);
    void *(WINAPI *alloc)(Malloc *self, DWORD size);
    void *(WINAPI *realloc)(Malloc *self, void *block, DWORD size);
    void(WINAPI *free)(Malloc *self, void *block);
    DWORD(WINAPI *get_size)(Malloc *self, void *block);
    int(WINAPI *did_alloc)(Malloc *self, void *block);
    void(WINAPI *heap_minimize)(Malloc *self);
} MallocVtbl;
struct Malloc {
    const MallocVtbl *vtbl;
};

IMPORT LONG WINAPI SHGetMalloc(Malloc **out);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **idl);
IMPORT BOOL WINAPI SHGetPathFromIDListA(const void *idl, char *path);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static Malloc *malloc;

static void note(const char *name, const char *what, DWORD value) {
    put(name);
    put(".");
    put(what);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
}

static int starts(const char *text, const char *prefix) {
    while (*prefix) {
        if (*text++ != *prefix++) {
            return 0;
        }
    }
    return 1;
}

static int ends(const char *text, const char *suffix) {
    const char *t = text;
    const char *s = suffix;
    while (*t) {
        t++;
    }
    while (*s) {
        s++;
    }
    while (s > suffix) {
        if (t == text || *--t != *--s) {
            return 0;
        }
    }
    return 1;
}

static void location(const char *name, int folder, const char *suffix) {
    void *idl = (void *)0x12345678;
    unsigned char *item;
    DWORD total = 0;
    DWORD items = 0;
    char path[300];
    LONG hr;
    SetLastError(MARK);
    hr = SHGetSpecialFolderLocation(NULL, folder, &idl);
    put(name);
    put(".hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(GetLastError());
    put(" idl=");
    put_hex(idl == NULL ? 0u : idl == (void *)0x12345678 ? 1u : 2u);
    put("\r\n");
    SetLastError(MARK);
    if (hr != 0 || idl == NULL || idl == (void *)0x12345678) {
        return;
    }
    item = (unsigned char *)idl;
    while (item[0] | item[1]) {
        DWORD size = (DWORD)(item[0] | (item[1] << 8));
        total += size;
        items++;
        item += size;
    }
    total += 2;
    put(name);
    put(".idl items=");
    put_hex(items);
    put(" get_size=");
    put_hex(malloc->vtbl->get_size(malloc, idl) >= total);
    put(" did=");
    put_hex((DWORD)malloc->vtbl->did_alloc(malloc, idl));
    put("\r\n");
    path[0] = 'x';
    path[1] = 0;
    SetLastError(MARK);
    put(name);
    put(".path=");
    put_hex((DWORD)SHGetPathFromIDListA(idl, path));
    put(" error=");
    put_hex(GetLastError());
    put(" users=");
    put_hex(starts(path, "C:\\Users\\"));
    put(" suffix=");
    put_hex(ends(path, suffix));
    put("\r\n");
    SetLastError(MARK);
    malloc->vtbl->free(malloc, idl);
    note(name, "free", 0);
}

void entry(void) {
    char path[8];
    void *idl = (void *)0x12345678;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shfolder: start\r\n");
    SetLastError(MARK);
    note("malloc", "hr", (DWORD)SHGetMalloc(&malloc));
    location("personal", 0x05, "\\Documents");
    location("appdata", 0x1A, "\\AppData\\Roaming");
    location("local_appdata", 0x1C, "\\AppData\\Local");
    location("unknown", 0x7F, "");
    location("program_files", 0x26, "\\Program Files (x86)");
    path[0] = 'x';
    path[1] = 0;
    SetLastError(MARK);
    note("null_idl", "path", (DWORD)SHGetPathFromIDListA(NULL, path));
    note("null_idl", "first", (unsigned char)path[0]);
    SetLastError(MARK);
    note("null_out", "hr", (DWORD)SHGetSpecialFolderLocation(NULL, 0x05, NULL));
    note("unused", "idl", idl == (void *)0x12345678);
    put("shfolder: exit\r\n");
    ExitProcess(42);
}
