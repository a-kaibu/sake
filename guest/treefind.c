/*
 * imagehlp の MakeSureDirectoryPathExists と SearchTreeForFile のゲスト。作られるディレクトリ、戻り値と最後のエラー、
 * 見つける順 (同じ名前が浅い所と深い所、二つの枝にあるとき)、受け取る道筋の形を書く。現在のディレクトリは実行ごとに
 * 違うので、受け取った道筋の先頭が現在のディレクトリなら <cwd> と書く。MAX_PATH を超える道筋は長さと末尾を書く。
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

static char padded[600];

static void made(const char *path, const char *look) {
    DWORD result, error;
    SetLastError(MARK);
    result = (DWORD)MakeSureDirectoryPathExists(path);
    error = GetLastError();
    put("make");
    if (path == padded) {
        put("[long]");
    } else if (path != NULL && path[0] != 0 && path[1] == ':' && path[2] == 't') {
        put("[drive-relative]");
    } else {
        put_text(path);
    }
    put_value(" result", result);
    put_value(" error", error);
    if (look != NULL) {
        put(" look");
        put_text(look);
        put_value("", GetFileAttributesA(look));
    }
    put("\r\n");
}


/*
 * 現在のディレクトリから書いた、全体が length 文字の tf の道筋。間を ".\" で埋め、一文字余れば区切りを重ねる
 * (現在のディレクトリの長さが違っても、同じ長さになる)。
 */
static void long_root(DWORD length) {
    DWORD i, at;
    for (at = 0; at < cwd_length; at++) {
        padded[at] = cwd[at];
    }
    /* ドライブの根は区切りで終わる。 */
    if (padded[at - 1] != '\\') {
        padded[at++] = '\\';
    }
    if ((length - at - 2) % 2 != 0) {
        padded[at++] = '\\';
    }
    for (i = (length - at - 2) / 2; i != 0; i--) {
        padded[at++] = '.';
        padded[at++] = '\\';
    }
    padded[at++] = 't';
    padded[at++] = 'f';
    padded[at] = 0;
}

/* 現在のディレクトリから書いた、全体が length 文字の tf の下の長い名前。 */
static void long_directory(DWORD length) {
    DWORD at;
    for (at = 0; at < cwd_length; at++) {
        padded[at] = cwd[at];
    }
    /* ドライブの根は区切りで終わる。 */
    if (padded[at - 1] != '\\') {
        padded[at++] = '\\';
    }
    padded[at++] = 't';
    padded[at++] = 'f';
    padded[at++] = '\\';
    while (at < length) {
        padded[at++] = 'n';
    }
    padded[at] = 0;
}

static void long_name(DWORD length) {
    DWORD i;
    for (i = 0; i < length; i++) {
        padded[i] = 'n';
    }
    padded[length] = 0;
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
    for (i = 0; root != NULL && root[i] != 0; i++) {
    }
    if (root != NULL && i > 100) {
        put_value("[long]", i);
    } else {
        put_text(root);
    }
    if (name != NULL && name == padded) {
        put("[long name]");
    } else {
        put_text(name);
    }
    put_value(" result", result);
    put_value(" error", error);
    for (same = 0; same < cwd_length; same++) {
        if ((found[same] | 0x20) != (cwd[same] | 0x20)) {
            break;
        }
    }
    for (i = 0; i < sizeof found - 1 && found[i] != 0; i++) {
    }
    if (found[0] == '#') {
        put(" found=untouched");
    } else if (i > 200) {
        put_value(" length", i);
        put(" tail=");
        put_text(found + i - 12);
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
    static char relative[] = "C:tf\\dr\\rel\\";
    static const DWORD TOTALS[] = {247, 248, 259, 260, 261};
    static const char *const FILES[] = {
        "tf\\top", "tf\\a\\top", "tf\\a\\both", "tf\\b\\both", "tf\\b\\c\\deep", "tf\\zz", "tf\\a\\zz", "tf\\b\\c\\Mixed.Txt", "tf\\a\\x\\y\\prio", "tf\\b\\prio",
    };
    static const char *const CLEAN_FILES[] = {
        "tf\\top", "tf\\a\\top", "tf\\a\\both", "tf\\b\\both", "tf\\b\\c\\deep", "tf\\zz", "tf\\a\\zz", "tf\\b\\c\\Mixed.Txt", "tf\\a\\x\\y\\prio", "tf\\b\\prio",
    };
    static const char *const CLEAN_DIRS[] = {
        "tf\\b\\c",  "tf\\b", "tf\\a\\x\\y", "tf\\a\\x", "tf\\a", "tf\\dr\\rel", "tf\\dr",       "tf\\m\\n\\o", "tf\\m\\n", "tf\\m",  "tf\\p\\q", "tf\\p",  "tf\\r\\s", "tf\\r",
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
    CreateDirectoryA("tf\\a\\x", NULL);
    CreateDirectoryA("tf\\a\\x\\y", NULL);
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
    made("Q:\\", NULL);
    made("Q:", NULL);
    made("\\\\nohost", NULL);
    made("\\\\nohost\\share", NULL);
    made("\\\\nohost\\share\\", NULL);
    made("\\\\?\\Q:\\x\\", NULL);
    relative[0] = cwd[0];
    put("relative ");
    made(relative, "tf\\dr\\rel");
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
    searched("tf", "prio");
    searched("tf", "*");
    searched("tf\\a", "*");
    searched("tf", "?eep");
    searched("tf", "d*p");
    searched("tf", "b*");
    searched("tf", "*.txt");
    searched("tf", "c/deep");
    searched("tf", "deep\\");
    searched("tf", "c\\");
    searched("tf", "a|b");
    searched("tf", "top.");
    searched("tf", "top..");
    searched("tf", "top ");
    searched("tf", "deep. .");
    searched("tf", "t*.");
    searched("tf", "*p.");
    searched("tf", "mixed.*.");
    searched("tf", ".");
    searched("tf", "..");
    searched("tf/", "deep");
    searched("tf\\b\\", "deep");
    long_root(200);
    searched(padded, "deep");
    for (i = 250; i <= 264; i++) {
        long_root(i);
        searched(padded, "top");
        searched(padded, "deep");
    }
    for (i = 259; i <= 262; i++) {
        long_name(i);
        searched("tf", padded);
        made(padded, NULL);
    }
    long_name(300);
    searched("tf", padded);
    padded[290] = '\\';
    padded[291] = 't';
    padded[292] = 'o';
    padded[293] = 'p';
    padded[294] = 0;
    searched("tf", padded);
    for (i = 0; i < COUNT(TOTALS); i++) {
        long_directory(TOTALS[i]);
        /* MAX_PATH を超える名前は MakeSureDirectoryPathExists だけに渡す。 */
        if (TOTALS[i] < 260) {
            SetLastError(MARK);
            put_value("create-long", TOTALS[i]);
            put_value(" result", (DWORD)CreateDirectoryA(padded, NULL));
            put_value(" error", GetLastError());
            put("\r\n");
            RemoveDirectoryA(padded);
        }
        padded[TOTALS[i]] = '\\';
        padded[TOTALS[i] + 1] = 0;
        made(padded, NULL);
        padded[TOTALS[i]] = 0;
        if (TOTALS[i] < 260) {
            RemoveDirectoryA(padded);
        }
    }
    SetLastError(MARK);
    put_value("search-null-buffer-none", (DWORD)SearchTreeForFile("tf", "none", NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("search-null-buffer", (DWORD)SearchTreeForFile("tf", "deep", NULL));
    put_value(" error", GetLastError());
    put("\r\n");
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
