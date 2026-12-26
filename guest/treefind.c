/*
 * imagehlp の MakeSureDirectoryPathExists と SearchTreeForFile のゲスト。作られるディレクトリ、戻り値と最後のエラー、
 * 見つける順 (同じ名前が浅い所と深い所、二つの枝にあるとき)、受け取る道筋の形を書く。現在のディレクトリは実行ごとに
 * 違うので、受け取った道筋の先頭が現在のディレクトリなら <cwd> と書く。
 */
#include "out.h"

IMPORT BOOL WINAPI MakeSureDirectoryPathExists(LPCSTR path);
IMPORT BOOL WINAPI SearchTreeForFile(LPCSTR root, LPCSTR name, char *found);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static char cwd[300];
static DWORD cwd_length;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_text(const char *text) {
    put("[");
    put(text == NULL ? "(null)" : text);
    put("]");
}

static void made(const char *path, const char *look) {
    DWORD result, error;
    SetLastError(MARK);
    result = (DWORD)MakeSureDirectoryPathExists(path);
    error = GetLastError();
    put("make");
    put_text(path);
    put_value(" result", result);
    put_value(" error", error);
    if (look != NULL) {
        put(" look");
        put_text(look);
        put_value("", GetFileAttributesA(look));
    }
    put("\r\n");
}

static void searched(const char *root, const char *name) {
    static char found[600];
    DWORD result, error, i, same;
    for (i = 0; i < sizeof found - 1; i++) {
        found[i] = '#';
    }
    found[sizeof found - 1] = 0;
    SetLastError(MARK);
    result = (DWORD)SearchTreeForFile(root, name, found);
    error = GetLastError();
    put("search");
    put_text(root);
    put_text(name);
    put_value(" result", result);
    put_value(" error", error);
    for (same = 0; same < cwd_length; same++) {
        if ((found[same] | 0x20) != (cwd[same] | 0x20)) {
            break;
        }
    }
    if (found[0] == '#') {
        put(" found=untouched");
    } else if (same == cwd_length) {
        put(" found=<cwd>");
        put_text(found + cwd_length);
    } else {
        put(" found=");
        put_text(found);
    }
    put("\r\n");
}

static void file(const char *name) {
    HANDLE handle = CreateFileA(name, 0x40000000u, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    CloseHandle(handle);
}

void entry(void) {
    static const char *const FILES[] = {
        "tf\\top", "tf\\a\\top", "tf\\a\\both", "tf\\b\\both", "tf\\b\\c\\deep", "tf\\zz", "tf\\a\\zz", "tf\\b\\c\\Mixed.Txt",
    };
    static const char *const CLEAN_FILES[] = {
        "tf\\top", "tf\\a\\top", "tf\\a\\both", "tf\\b\\both", "tf\\b\\c\\deep", "tf\\zz", "tf\\a\\zz", "tf\\b\\c\\Mixed.Txt",
    };
    static const char *const CLEAN_DIRS[] = {
        "tf\\b\\c",  "tf\\b", "tf\\a",       "tf\\m\\n\\o", "tf\\m\\n", "tf\\m",  "tf\\p\\q", "tf\\p",  "tf\\r\\s", "tf\\r",
        "tf\\t\\u",  "tf\\t", "tf\\v",       "tf\\w",       "tf\\x",    "tf\\y",  "tf",
    };
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("treefind: start\r\n");
    cwd_length = GetCurrentDirectoryA(sizeof cwd, cwd);
    CreateDirectoryA("tf", NULL);
    CreateDirectoryA("tf\\a", NULL);
    CreateDirectoryA("tf\\b", NULL);
    CreateDirectoryA("tf\\b\\c", NULL);
    for (i = 0; i < COUNT(FILES); i++) {
        file(FILES[i]);
    }
    made("tf\\m\\n\\o\\", "tf\\m\\n\\o");
    made("tf\\m\\n\\o\\", "tf\\m\\n\\o");
    made("tf\\p\\q\\file.txt", "tf\\p\\q");
    made("tf\\r\\s", "tf\\r\\s");
    made("tf/t/u/", "tf\\t\\u");
    made("tf\\v\\..\\w\\", "tf\\v");
    made("tf\\top\\x\\", "tf\\top\\x");
    made("tf\\top\\", "tf\\top");
    made("tf\\x\\*\\y\\", "tf\\x");
    made("tf\\y\\\\z", "tf\\y\\z");
    made("noslash", "noslash");
    made("\\", NULL);
    made("C:\\", NULL);
    made("Q:\\no\\", NULL);
    made("", NULL);
    made(NULL, NULL);
    searched("tf", "top");
    searched("tf", "both");
    searched("tf", "deep");
    searched("tf", "zz");
    searched("tf", "mixed.txt");
    searched("tf", "MIXED.TXT");
    searched("tf\\", "deep");
    searched("tf\\b", "deep");
    searched(".\\tf\\a\\..\\b", "deep");
    searched("tf/b", "deep");
    searched("tf", "c\\deep");
    searched("tf", "b\\c\\deep");
    searched("tf", "x\\deep");
    searched("tf", "c");
    searched("tf", "de*");
    searched("tf", "none");
    searched("tf", "");
    searched("", "top");
    searched("tf\\top", "top");
    searched("tf\\none", "top");
    searched("tf\\none\\more", "top");
    searched(NULL, "top");
    searched("tf", NULL);
    for (i = 0; i < COUNT(CLEAN_FILES); i++) {
        DeleteFileA(CLEAN_FILES[i]);
    }
    for (i = 0; i < COUNT(CLEAN_DIRS); i++) {
        RemoveDirectoryA(CLEAN_DIRS[i]);
    }
    put_value("clean", GetFileAttributesA("tf"));
    put("\r\ntreefind: end\r\n");
    ExitProcess(42);
}
