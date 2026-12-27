/*
 * 途中ごとディレクトリを作る shell32 の関数の縦断シナリオ (SHCreateDirectory・SHCreateDirectoryExA・
 * SHCreateDirectoryExW)。
 *
 * 名前ごとに 3 つの関数の答えと最後のエラーを書き、作れた (作れなかった) ディレクトリの有無を書く。答えが
 * 名前の形で分かれるので、完全な名前、ドライブの無い名前、ドライブだけの相対の名前を並べる。
 */
#include "out.h"
#include "shmkdir_workdir.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD length;
    LPVOID descriptor;
    BOOL inherit;
} SECURITY;

IMPORT int WINAPI SHCreateDirectory(HANDLE window, const WCHAR *path);
IMPORT int WINAPI SHCreateDirectoryExA(HANDLE window, LPCSTR path, const SECURITY *security);
IMPORT int WINAPI SHCreateDirectoryExW(HANDLE window, const WCHAR *path, const SECURITY *security);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *path);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static char here[260];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
}

static const WCHAR *widened(const char *text) {
    static WCHAR wide[600];
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    wide[i] = 0;
    return wide;
}

/* 現在のディレクトリに `tail` を続ける。 */
static const char *full(const char *tail) {
    static char path[600];
    DWORD at;
    DWORD i;
    for (at = 0; here[at] != 0; at++) {
        path[at] = here[at];
    }
    if (path[at - 1] != '\\') {
        path[at++] = '\\';
    }
    for (i = 0; tail[i] != 0; i++) {
        path[at++] = tail[i];
    }
    path[at] = 0;
    return path;
}

static void there(const char *name) {
    DWORD attributes = GetFileAttributesA(name);
    put(" ");
    put(name);
    put(attributes == 0xFFFFFFFFu ? ":-" : attributes & 0x10 ? ":d" : ":f");
}

/* 3 つの関数で同じ名前 `name` を順に作る。2 つ目からは 1 つ目が作ったものがある。 */
static void make(const char *label, const char *name) {
    put("make [");
    put(label);
    put("]");
    SetLastError(MARK);
    answer(" a", (DWORD)SHCreateDirectoryExA(NULL, name, NULL));
    SetLastError(MARK);
    answer(" w", (DWORD)SHCreateDirectoryExW(NULL, name == NULL ? NULL : widened(name), NULL));
    SetLastError(MARK);
    answer(" plain", (DWORD)SHCreateDirectory(NULL, name == NULL ? NULL : widened(name)));
    put("\r\n");
}

static void seen(const char *const *names, DWORD count) {
    DWORD i;
    put("there");
    for (i = 0; i < count; i++) {
        there(names[i]);
    }
    put("\r\n");
}

void entry(void) {
    static const char *const NAMES[] = {
        "sf\\a\\b\\c", "sf\\a\\b\\c", "sf\\a\\b", "sf\\file", "sf\\file\\under", "sf\\file\\under\\deeper", "sf\\trail\\",
        "sf\\bad*name", "sf\\made\\bad*name\\x", "sf\\dots\\..\\up", "sf\\double\\\\\\slash",
        "sf/forward/slash", "sf/slashed", "sf\\a/b2", "sf\\m\\..\\n\\o",
    };
    static const char *const MADE[] = {
        "sf\\a\\b\\c", "sf\\trail", "sf\\made", "sf\\dots", "sf\\up", "sf\\double\\slash",
        "sf\\forward\\slash", "sf\\slashed", "sf\\a\\b2", "sf\\m", "sf\\n\\o",
    };
    static const DWORD LENGTHS[] = {200, 247, 248, 255, 259};
    static char long_name[600];
    static const SECURITY PLAIN = {sizeof(SECURITY), NULL, FALSE};
    DWORD done;
    DWORD i;
    DWORD at;
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shmkdir: start\r\n");
    if (!fresh_workdir()) {
        ExitProcess(1);
    }
    at = GetCurrentDirectoryA(sizeof here, here);
    /* 絶対の名前の長さをそろえる測定より前に、作業場所の長さを確かめる。 */
    if (at == 0 || at >= sizeof here || at + sizeof("\\sf\\long") > LENGTHS[0]) {
        ExitProcess(1);
    }
    CreateDirectoryA("sf", NULL);
    file = CreateFileA("sf\\file", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "sake", 4, &done, NULL);
    CloseHandle(file);
    for (i = 0; i < COUNT(NAMES); i++) {
        make(NAMES[i], full(NAMES[i]));
    }
    seen(MADE, COUNT(MADE));
    SetLastError(MARK);
    answer("security", (DWORD)SHCreateDirectoryExA(NULL, full("sf\\secured\\x"), &PLAIN));
    there("sf\\secured\\x");
    put("\r\n");
    make("relative", "sf\\relative");
    make("dot relative", ".\\sf\\relative");
    {
        /* 今のドライブの今のディレクトリからの名前 (ドライブごとの今のディレクトリは、ドライブを変えると分からない)。 */
        static char drive[] = "?:sf\\relative";
        drive[0] = here[0];
        make("drive relative", drive);
    }
    make("rooted", full("sf\\rooted\\x") + 2);
    make("empty", "");
    make("null", NULL);
    /* MAX_PATH の手前の長さの名前。現在のディレクトリの長さに依らないように、全体の長さを決めて作る。 */
    for (i = 0; i < COUNT(LENGTHS); i++) {
        const char *base = full("sf\\long");
        for (at = 0; base[at] != 0; at++) {
            long_name[at] = base[at];
        }
        long_name[at - 1] = (char)('a' + i);
        for (; at < LENGTHS[i]; at++) {
            long_name[at] = at % 10 == 0 && at + 1 < LENGTHS[i] ? '\\' : 'n';
        }
        long_name[at] = 0;
        put_value("length", at);
        SetLastError(MARK);
        answer(" a", (DWORD)SHCreateDirectoryExA(NULL, long_name, NULL));
        put(GetFileAttributesA(long_name) == 0xFFFFFFFFu ? " made=0" : " made=1");
        while (long_name[--at] != '\\') {
        }
        long_name[at] = 0;
        put(GetFileAttributesA(long_name) == 0xFFFFFFFFu ? " above=0" : " above=1");
        put("\r\n");
    }
    {
        static const char *const AFTER[] = {"sf\\relative", "sf\\rooted\\x"};
        seen(AFTER, COUNT(AFTER));
    }
    put("shmkdir: end\r\n");
    ExitProcess(42);
}
