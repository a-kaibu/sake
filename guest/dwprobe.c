/* 一時の測定: dwunder の関数をそのまま起こした側で動かし、最後のエラーの行だけを親が書く。 */
#define entry dwunder_entry
#include "dwunder.c"
#undef entry

IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI ReadFile(HANDLE file, void *buffer, DWORD size, DWORD *read, void *overlapped);

static void probe_child(const char *kinds) {
    DWORD i;
    out = CreateFileA("dwprobe.out", 0x40000000u, 1, NULL, 2, 0x80, NULL);
    DWriteCreateFactory(1, &IID_FACTORY, &factory);
    SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 0);
    renderer = LINED;
    for (i = 0; kinds[i]; i++) {
        if (kinds[i] == 's') {
            sizes();
        }
        if (kinds[i] == 'S') {
            split();
        }
        if (kinds[i] == 'w') {
            DWORD code = 0;
            run_self("-", &code);
        }
    }
    ExitProcess(0);
}

static void shown(void) {
    static char text[0x8000];
    DWORD got = 0, i, start = 0;
    HANDLE file = CreateFileA("dwprobe.out", 0x80000000u, 3, NULL, 3, 0x80, NULL);
    ReadFile(file, text, sizeof text - 1, &got, NULL);
    CloseHandle(file);
    for (i = 0; i < got; i++) {
        if (text[i] == '\n') {
            DWORD k;
            for (k = start; k + 6 < i; k++) {
                if (text[k] == 'e' && text[k + 1] == 'r' && text[k + 2] == 'r' && text[k + 3] == 'o') {
                    text[i] = 0;
                    put(text + start);
                    put("\n");
                    break;
                }
            }
            start = i + 1;
        }
    }
}

void entry(void) {
    static const char *const ROWS[] = {"sS", "S", "wsS", "-"};
    const char *kinds = self_argument();
    DWORD i, code;
    if (kinds != NULL) {
        probe_child(kinds);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwprobe: start\r\n");
    for (i = 0; i < COUNT(ROWS); i++) {
        run_self(ROWS[i], &code);
        put(ROWS[i]);
        put(":\r\n");
        shown();
    }
    put("dwprobe: done\r\n");
    ExitProcess(42);
}
