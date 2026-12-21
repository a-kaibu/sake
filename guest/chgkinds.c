/*
 * ファイルの操作ごとに、どの種類の変化の通知 (FindFirstChangeNotificationA のフィルタのビット) が合図されるかの表。
 *
 * 操作の前にフィルタのビットごとの通知を新しく作り、操作の後 200 ms 待って、合図されたビットの組を書く。続けて
 * FindNextChangeNotification を呼び、すぐ合図された (二つ目の変化が溜まっていた) ビットの組を again に書く。
 * 見張るのは DIR だけ (下のディレクトリは見ない)。deep は下も見る同じ組。
 *
 * 書くビットは FILE_NAME・DIR_NAME・ATTRIBUTES・SIZE・LAST_WRITE。LAST_ACCESS は同じ操作でも実行のたびに変わり、CREATION は
 * 消したばかりの名前を 15 秒覚える NTFS の仕組みで変わるので、書かない。
 */
#include "out.h"

IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindNextChangeNotification(HANDLE handle);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE handle);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI MoveFileExA(LPCSTR from, LPCSTR to, DWORD flags);
IMPORT DWORD WINAPI GetTempFileNameA(LPCSTR dir, LPCSTR prefix, DWORD unique, char *name);
IMPORT DWORD WINAPI SetFilePointer(HANDLE file, LONG by, LONG *high, DWORD how);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);

#define DIR "sake_chgkinds"
#define A DIR "\\a"
#define B DIR "\\b"
#define C DIR "\\c"
#define D DIR "\\d"
#define E DIR "\\e"
#define F DIR "\\f"
#define SUB DIR "\\sub"
#define INNER SUB "\\inner"

#define KINDS 5
static const DWORD filters[KINDS] = {0x1, 0x2, 0x4, 0x8, 0x10};
static HANDLE file;

static void open(LPCSTR path, DWORD access, DWORD how) {
    file = CreateFileA(path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, how, 0, NULL);
}

static void grow(void) {
    DWORD written = 0;
    WriteFile(file, "sake", 4, &written, NULL);
}

static const char *operate(DWORD op) {
    static char name[260];
    char byte;
    DWORD got = 0;
    switch (op) {
    case 0: open(A, GENERIC_WRITE, CREATE_ALWAYS); return "create";
    case 1: grow(); return "write";
    case 2: CloseHandle(file); return "close.written";
    case 3: open(A, GENERIC_WRITE, OPEN_EXISTING); return "open.write";
    case 4: CloseHandle(file); return "close.unwritten";
    case 5: open(A, GENERIC_WRITE, OPEN_EXISTING); grow(); CloseHandle(file); return "rewrite";
    case 6: open(A, GENERIC_WRITE, OPEN_EXISTING); WriteFile(file, "", 0, &got, NULL); CloseHandle(file); return "write.empty";
    case 7: open(A, GENERIC_READ, OPEN_EXISTING); ReadFile(file, &byte, 1, &got, NULL); CloseHandle(file); return "read";
    case 8: open(A, GENERIC_WRITE, OPEN_EXISTING); SetFilePointer(file, 4, NULL, 0); SetEndOfFile(file); return "set_end.same";
    case 9: CloseHandle(file); return "close.set_end.same";
    case 10: open(A, GENERIC_WRITE, OPEN_EXISTING); SetFilePointer(file, 2, NULL, 0); SetEndOfFile(file); return "set_end";
    case 11: CloseHandle(file); return "close.set_end";
    case 12: open(A, GENERIC_WRITE, CREATE_ALWAYS); return "truncate";
    case 13: CloseHandle(file); return "close.truncated";
    case 14: open(A, GENERIC_WRITE, CREATE_ALWAYS); CloseHandle(file); return "truncate.empty";
    case 15: open(A, GENERIC_WRITE, 5u); CloseHandle(file); return "open.truncate.empty";
    case 16: open(A, GENERIC_WRITE, OPEN_EXISTING); grow(); CloseHandle(file); return "fill";
    case 17: open(A, GENERIC_WRITE, 5u); CloseHandle(file); return "open.truncate";
    case 18: SetFileAttributesA(A, 0x2); return "hide";
    case 19: SetFileAttributesA(A, 0x2); return "hide.same";
    case 20: SetFileAttributesA(A, 0x80); return "show";
    case 21: CopyFileA(A, B, TRUE); return "copy.empty";
    case 22: DeleteFileA(B); return "delete";
    case 23: open(A, GENERIC_WRITE, OPEN_EXISTING); grow(); CloseHandle(file); return "fill.again";
    case 24: CopyFileA(A, C, TRUE); return "copy";
    case 25: CopyFileA(A, C, FALSE); return "copy.over";
    case 26: CopyFileA(A, C, TRUE); return "copy.fails";
    case 27: SetFileAttributesA(A, 0x80); return "unarchive";
    case 28: MoveFileA(A, D); return "move";
    case 29: MoveFileA(D, E); return "move.archived";
    case 30: MoveFileExA(E, C, 1); return "move.over";
    case 31: MoveFileA(C, SUB "\\a"); return "move.down";
    case 32: MoveFileA(SUB "\\a", F); return "move.up";
    case 33: GetTempFileNameA(DIR, "t", 0x1234, name); open(name, GENERIC_WRITE, CREATE_NEW); CloseHandle(file); return "temp";
    case 34: DeleteFileA(name); return "temp.delete";
    case 35: open(INNER, GENERIC_WRITE, CREATE_ALWAYS); CloseHandle(file); return "sub.create";
    case 36: open(INNER, GENERIC_WRITE, OPEN_EXISTING); grow(); CloseHandle(file); return "sub.fill";
    case 37: DeleteFileA(INNER); return "sub.delete";
    case 38: CreateDirectoryA(SUB "\\deeper", NULL); return "sub.mkdir";
    case 39: RemoveDirectoryA(SUB "\\deeper"); return "sub.rmdir";
    case 40: CreateDirectoryA(DIR "\\dir", NULL); return "mkdir";
    case 41: MoveFileA(DIR "\\dir", DIR "\\moved"); return "mvdir";
    case 42: RemoveDirectoryA(DIR "\\moved"); return "rmdir";
    case 43: DeleteFileA(F); return "delete.last";
    default: return NULL;
    }
}

static DWORD signaled(HANDLE *handles) {
    DWORD mask = 0;
    DWORD i;
    for (i = 0; i < KINDS; i++) {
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
    for (i = 0; i < KINDS; i++) {
        FindNextChangeNotification(handles[i]);
    }
    put(" again=");
    put_hex(signaled(handles));
    for (i = 0; i < KINDS; i++) {
        FindCloseChangeNotification(handles[i]);
    }
}

/* 見張っているディレクトリそのものを移すか消す。 */
static void whole(BOOL remove) {
    HANDLE handles[KINDS];
    DWORD i;
    CreateDirectoryA(DIR "\\own", NULL);
    for (i = 0; i < KINDS; i++) {
        handles[i] = FindFirstChangeNotificationA(DIR "\\own", FALSE, filters[i]);
    }
    SetLastError(1234);
    line(remove ? "own.remove" : "own.move", (DWORD)(remove ? RemoveDirectoryA(DIR "\\own") : MoveFileA(DIR "\\own", DIR "\\away")));
    line("own.error", GetLastError());
    Sleep(200);
    line("own.old", GetFileAttributesA(DIR "\\own"));
    line("own.new", GetFileAttributesA(DIR "\\away"));
    if (!remove) {
        line("own.moved", signaled(handles));
        CreateDirectoryA(DIR "\\away\\deeper", NULL);
        Sleep(200);
    }
    if (remove) {
        line("own.signaled", signaled(handles));
        SetLastError(1234);
        line("own.next", (DWORD)FindNextChangeNotification(handles[0]));
        line("own.next.error", GetLastError());
        line("own.next.signaled", signaled(handles));
        SetLastError(1234);
        line("own.next.again", (DWORD)FindNextChangeNotification(handles[0]));
        line("own.next.again.error", GetLastError());
        SetLastError(1234);
        line("own.next.closed", (DWORD)FindCloseChangeNotification(handles[0]));
        line("own.next.closed.error", GetLastError());
        for (i = 1; i < KINDS; i++) {
            FindCloseChangeNotification(handles[i]);
        }
        return;
    }
    report("own.after=", handles);
    put("\r\n");
    RemoveDirectoryA(DIR "\\away\\deeper");
    RemoveDirectoryA(DIR "\\away");
}

/* 合図される前に FindNextChangeNotification を呼んだ通知へ、変化を changes 回起こし、続けて待ち直す。 */
static void eager(const char *name, DWORD early, DWORD changes) {
    HANDLE handles[1];
    DWORD i;
    handles[0] = FindFirstChangeNotificationA(DIR, FALSE, 0x1);
    put(name);
    for (i = 0; i < early; i++) {
        SetLastError(1234);
        put(" early=");
        put_hex((DWORD)FindNextChangeNotification(handles[0]));
        put(" error=");
        put_hex(GetLastError());
    }
    for (i = 0; i < changes; i++) {
        open(B, GENERIC_WRITE, CREATE_ALWAYS);
        CloseHandle(file);
        DeleteFileA(B);
    }
    Sleep(200);
    for (i = 0; i < 4; i++) {
        put(" signaled=");
        put_hex(WaitForSingleObject(handles[0], 0));
        FindNextChangeNotification(handles[0]);
    }
    put("\r\n");
    FindCloseChangeNotification(handles[0]);
}

void entry(void) {
    HANDLE near[KINDS];
    HANDLE deep[KINDS];
    DWORD op;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(DIR, NULL);
    CreateDirectoryA(SUB, NULL);
    for (op = 0;; op++) {
        const char *name;
        for (i = 0; i < KINDS; i++) {
            near[i] = FindFirstChangeNotificationA(DIR, FALSE, filters[i]);
            deep[i] = FindFirstChangeNotificationA(DIR, TRUE, filters[i]);
        }
        name = operate(op);
        if (name == NULL) {
            break;
        }
        put(name);
        Sleep(200);
        report("=", near);
        report(" deep=", deep);
        put("\r\n");
    }
    whole(FALSE);
    whole(TRUE);
    eager("eager.none", 0, 1);
    eager("eager.quiet", 1, 0);
    eager("eager.once", 1, 1);
    eager("eager.twice", 2, 1);
    eager("eager.many", 2, 3);
    RemoveDirectoryA(SUB);
    line("cleanup", (DWORD)RemoveDirectoryA(DIR));
    put("chgkinds: exit\r\n");
    ExitProcess(42);
}
