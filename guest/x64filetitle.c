/* x64 の GetFileTitle: 道筋と見せる名前の番地は 8 バイトで、大きさは 16 ビット。答えと書いた列を 32 ビットと比べる。 */
#include "row.h"

typedef unsigned short WCHAR;

IMPORT short WINAPI GetFileTitleA(const char *file, char *title, unsigned short size);
IMPORT short WINAPI GetFileTitleW(const WCHAR *file, WCHAR *title, unsigned short size);

static char title[64];
static WCHAR wide_title[64];
static WCHAR wide_path[64];

static void narrow(const char *name, const char *file, char *out_title, unsigned short size) {
    short answer;
    DWORD error;
    int i;
    for (i = 0; i < 63; i++) {
        title[i] = 'x';
    }
    title[63] = 0;
    SetLastError(MARK);
    answer = GetFileTitleA(file, out_title, size);
    error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)(int)answer);
    add(',');
    add_text(title[0] == 'x' && title[1] == 'x' ? "=" : title);
    add_error(error);
    finish();
}

static void wide(const char *name, const char *file, WCHAR *out_title, unsigned short size) {
    short answer;
    DWORD error;
    int i;
    for (i = 0; file != 0 && file[i] != 0; i++) {
        wide_path[i] = (WCHAR)(unsigned char)file[i];
    }
    wide_path[i] = 0;
    for (i = 0; i < 63; i++) {
        wide_title[i] = 'x';
    }
    wide_title[63] = 0;
    SetLastError(MARK);
    answer = GetFileTitleW(file != 0 ? wide_path : 0, out_title, size);
    error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)(int)answer);
    add(',');
    if (wide_title[0] == 'x' && wide_title[1] == 'x') {
        add('=');
    } else {
        for (i = 0; wide_title[i] != 0; i++) {
            add((char)wide_title[i]);
        }
    }
    add_error(error);
    finish();
}

void entry(void) {
    static const char *const FILES[] = {
        "C:\\dir\\file.txt", "C:\\dir.d\\file", "file.tar.gz", "a.lnk", "C:\\a*.", "a\\bc\\", "", "[a].txt",
    };
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(FILES) / sizeof(FILES[0]); i++) {
        narrow("a", FILES[i], title, 63);
        wide("w", FILES[i], wide_title, 63);
    }
    narrow("a-small", "C:\\dir\\file.txt", title, 4);
    wide("w-small", "C:\\dir\\file.txt", wide_title, 4);
    narrow("a-null", "C:\\dir\\file.txt", 0, 63);
    wide("w-null", "C:\\dir\\file.txt", 0, 63);
    wide("w-nofile", 0, wide_title, 63);
    narrow("a-nofile", 0, title, 63);
    ExitProcess(42);
}
