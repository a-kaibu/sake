/*
 * msvcrt.dll の tmpnam と _wtmpnam。
 *
 * 名前は番号でプロセスごとに変わるので、行は `頭の字|プロセスの番号の 32 進と同じか|残り` の形で書く。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

typedef unsigned short WCHAR;

IMPORT char *tmpnam(char *to);
IMPORT WCHAR *_wtmpnam(WCHAR *to);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT DWORD WINAPI GetFileAttributesA(const char *);

static char mine[32];

/* プロセスの番号の 32 進 (小文字) を書く。 */
static void number32(char *to, DWORD value) {
    char reversed[8];
    int count = 0;
    do {
        DWORD digit = value & 31u;
        reversed[count++] = (char)(digit < 10 ? '0' + digit : 'a' + (digit - 10));
        value >>= 5;
    } while (value != 0);
    while (count > 0) {
        *to++ = reversed[--count];
    }
    *to = 0;
}

static void show(const char *name) {
    int length = 0;
    int i = 0;
    number32(mine, GetCurrentProcessId());
    while (name[length] != 0) {
        length++;
    }
    add(' ');
    if (length < 2) {
        add_text(name);
        return;
    }
    add(name[0]);
    add(name[1]);
    add('|');
    while (mine[i] != 0 && name[2 + i] == mine[i]) {
        i++;
    }
    add(mine[i] == 0 ? '=' : '?');
    add('|');
    add_text(name + 2 + i);
}

static void show_wide(const WCHAR *name) {
    static char narrow[64];
    int i = 0;
    while (i < 63 && name[i] != 0) {
        narrow[i] = (char)name[i];
        i++;
    }
    narrow[i] = 0;
    show(narrow);
}

static DWORD into_buffer(void) {
    static char buffer[64];
    char *got = tmpnam(buffer);
    if (got != NULL) {
        show(got);
    }
    return (got == buffer) + 2 * (got == NULL);
}

static DWORD into_null(void) {
    char *got = tmpnam(NULL);
    char *again = tmpnam(NULL);
    int same = got == again;
    if (again != NULL) {
        show(again);
    }
    return same;
}

static DWORD wide_buffer(void) {
    static WCHAR buffer[64];
    WCHAR *got = _wtmpnam(buffer);
    if (got != NULL) {
        show_wide(got);
    }
    return (got == buffer) + 2 * (got == NULL);
}

static DWORD wide_null(void) {
    WCHAR *got = _wtmpnam(NULL);
    WCHAR *again = _wtmpnam(NULL);
    int same = got == again;
    if (again != NULL) {
        show_wide(again);
    }
    return same;
}

/* 次の番号の名前のファイルを先に作ると、その名前を飛ばすか。 */
static DWORD skips(void) {
    static char buffer[64];
    int length = 0;
    FILE *file;
    tmpnam(buffer);
    while (buffer[length] != 0) {
        length++;
    }
    /* 番号の最後の字を一つ進める。 */
    buffer[length - 1] = (char)(buffer[length - 1] == '9' ? 'a' : buffer[length - 1] + 1);
    file = fopen(buffer, "w");
    if (file == NULL) {
        return 9;
    }
    fclose(file);
    {
        static char next[64];
        tmpnam(next);
        show(next);
    }
    return GetFileAttributesA(buffer) != 0xFFFFFFFFu;
}

ROW(t_first, into_buffer())
ROW(t_second, into_buffer())
ROW(t_null, into_null())
ROW(w_first, wide_buffer())
ROW(w_null, wide_null())
ROW(t_third, into_buffer())
ROW(t_skip, skips())
ROW(t_after, into_buffer())

static char *others;

static DWORD WINAPI other(LPVOID argument) {
    (void)argument;
    others = tmpnam(NULL);
    return 0;
}

/* NULL を渡した時の入れ物はスレッドごとに別か。 */
static DWORD apart(void) {
    char *mine_buffer = tmpnam(NULL);
    HANDLE thread = CreateThread(NULL, 0, other, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    show(mine_buffer);
    return mine_buffer != others;
}

ROW(t_apart, apart())

static const Case CASES[] = {
    NAMED(t_first), NAMED(t_second), NAMED(t_null), NAMED(w_first), NAMED(w_null), NAMED(t_third), NAMED(t_skip), NAMED(t_after), NAMED(t_apart),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crttmpnam: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crttmpnam: end\r\n");
    ExitProcess(42);
}
