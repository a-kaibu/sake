/*
 * ファイルの操作ごとに、どの種類の変化の通知 (FindFirstChangeNotificationA のフィルタのビット) が合図されるかの表。
 *
 * 操作の前にフィルタのビットごとの通知を新しく作り、操作の後 200 ms 待って、合図されたビットの組を書く。続けて
 * FindNextChangeNotification を呼び、すぐ合図された (二つ目の変化が溜まっていた) ビットの組を again に書く。
 * 見張るのは DIR だけ (下のディレクトリは見ない)。deep は下も見る同じ組。
 */
#include "out.h"

IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindNextChangeNotification(HANDLE handle);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE handle);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);

#define DIR "sake_chgkinds"
#define A DIR "\\a"
#define B DIR "\\b"
#define SUB DIR "\\sub"
#define INNER SUB "\\inner"
#define OPS 27

static const DWORD filters[8] = {0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x100};
static HANDLE file;

static void open(LPCSTR path, DWORD access, DWORD how) {
    file = CreateFileA(path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, how, 0, NULL);
}

static void grow(void) {
    DWORD written = 0;
    WriteFile(file, "sake", 4, &written, NULL);
}

static const char *operate(DWORD op) {
    char byte;
    DWORD got = 0;
    switch (op) {
    case 0: open(A, GENERIC_WRITE, CREATE_ALWAYS); return "create";
    case 1: grow(); return "write";
    case 2: CloseHandle(file); return "close.written";
    case 3: open(A, GENERIC_WRITE, OPEN_EXISTING); return "open.write";
    case 4: CloseHandle(file); return "close.unwritten";
    case 5: open(A, GENERIC_WRITE, OPEN_EXISTING); grow(); CloseHandle(file); return "rewrite";
    case 6: open(A, GENERIC_READ, OPEN_EXISTING); ReadFile(file, &byte, 1, &got, NULL); CloseHandle(file); return "read";
    case 7: open(A, GENERIC_WRITE, OPEN_EXISTING); return "open.again";
    case 8: SetEndOfFile(file); return "set_end";
    case 9: CloseHandle(file); return "close.set_end";
    case 10: open(A, GENERIC_WRITE, CREATE_ALWAYS); return "truncate";
    case 11: CloseHandle(file); return "close.truncated";
    case 12: SetFileAttributesA(A, 0x2); return "hide";
    case 13: SetFileAttributesA(A, 0x2); return "hide.same";
    case 14: SetFileAttributesA(A, 0x80); return "show";
    case 15: CopyFileA(A, B, TRUE); return "copy";
    case 16: DeleteFileA(B); return "delete.copy";
    case 17: MoveFileA(A, B); return "move";
    case 18: MoveFileA(B, SUB "\\a"); return "move.down";
    case 19: MoveFileA(SUB "\\a", A); return "move.up";
    case 20: open(INNER, GENERIC_WRITE, CREATE_ALWAYS); grow(); CloseHandle(file); return "sub.create";
    case 21: DeleteFileA(INNER); return "sub.delete";
    case 22: CreateDirectoryA(SUB "\\deeper", NULL); return "sub.mkdir";
    case 23: RemoveDirectoryA(SUB "\\deeper"); return "sub.rmdir";
    case 24: CreateDirectoryA(DIR "\\dir", NULL); return "mkdir";
    case 25: RemoveDirectoryA(DIR "\\dir"); return "rmdir";
    default: DeleteFileA(A); return "delete";
    }
}

static DWORD signaled(HANDLE *handles) {
    DWORD mask = 0;
    DWORD i;
    for (i = 0; i < 8; i++) {
        if (WaitForSingleObject(handles[i], 0) == 0) {
            mask |= filters[i];
        }
    }
    return mask;
}

static void report(const char *name, HANDLE *handles) {
    DWORD i;
    put(name);
    put_hex(signaled(handles));
    for (i = 0; i < 8; i++) {
        FindNextChangeNotification(handles[i]);
    }
    put(" again=");
    put_hex(signaled(handles));
    for (i = 0; i < 8; i++) {
        FindCloseChangeNotification(handles[i]);
    }
}

void entry(void) {
    HANDLE near[8];
    HANDLE deep[8];
    DWORD op;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(DIR, NULL);
    CreateDirectoryA(SUB, NULL);
    for (op = 0; op < OPS; op++) {
        for (i = 0; i < 8; i++) {
            near[i] = FindFirstChangeNotificationA(DIR, FALSE, filters[i]);
            deep[i] = FindFirstChangeNotificationA(DIR, TRUE, filters[i]);
        }
        put(operate(op));
        Sleep(200);
        report("=", near);
        report(" deep=", deep);
        put("\r\n");
    }
    RemoveDirectoryA(SUB);
    line("cleanup", (DWORD)RemoveDirectoryA(DIR));
    put("chgkinds: exit\r\n");
    ExitProcess(42);
}
