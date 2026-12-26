/*
 * UTF-16 の名前でファイルの属性を引く縦断シナリオ (kernel32 の GetFileAttributesExW、shlwapi の PathFileExistsW)。
 * Unity 5.6 はデータのファイルごとに PathFileExistsW で有るかを、GetFileAttributesExW(名前, 0, ...) で属性と大きさを引く。
 *
 * 自分のディレクトリに attrex.tmp (5 バイト) と attrex.dir を作り、有るもの・無いもの・無いディレクトリの中・空の名前・NULL
 * を引く。C:\\ と C:\\Windows は置き場ごとに違うので、属性は GetFileAttributesW と同じかだけを書き、大きさは書かない。
 * 時刻は実行のたびに変わるので、FindFirstFile の代わりに GetFileTime と同じかだけを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef const unsigned short *WSTR;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
} ATTRIBUTES;

IMPORT BOOL WINAPI GetFileAttributesExW(WSTR name, DWORD level, LPVOID data);
IMPORT BOOL WINAPI GetFileAttributesExA(LPCSTR name, DWORD level, LPVOID data);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, DWORD *creation, DWORD *access, DWORD *write);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT DWORD WINAPI GetFileAttributesW(WSTR name);
IMPORT BOOL WINAPI PathFileExistsW(WSTR name);

#define MARK 1234u
#define FILL 0xA5A5A5A5u

static void widen(unsigned short *wide, const char *text) {
    DWORD i = 0;
    do {
        wide[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
}

static void look(const char *text, DWORD level) {
    unsigned short wide[300];
    ATTRIBUTES data;
    DWORD i, error, touched = 0;
    BOOL result;
    widen(wide, text);
    for (i = 0; i < sizeof data / 4; i++) {
        ((DWORD *)&data)[i] = FILL;
    }
    SetLastError(MARK);
    result = GetFileAttributesExW(wide, level, &data);
    error = GetLastError();
    put("ex[");
    put(text);
    put("] level=");
    put_hex(level);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    for (i = 0; i < sizeof data / 4; i++) {
        touched |= (DWORD)(((DWORD *)&data)[i] != FILL) << i;
    }
    put(" touched=");
    put_hex(touched);
    if (result && text[0] == 'C') {
        put(data.attributes == GetFileAttributesW(wide) ? " attributes=same" : " attributes=differ");
    } else if (result) {
        put(" attributes=");
        put_hex(data.attributes);
        put(" size=");
        put_hex(data.size_high);
        put(":");
        put_hex(data.size_low);
    }
    SetLastError(MARK);
    result = PathFileExistsW(wide);
    put(" exists=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* ANSI の名前の答え。 */
static void look_ansi(const char *text, DWORD level) {
    ATTRIBUTES data;
    DWORD i, error, touched = 0;
    BOOL result;
    for (i = 0; i < sizeof data / 4; i++) {
        ((DWORD *)&data)[i] = FILL;
    }
    SetLastError(MARK);
    result = GetFileAttributesExA(text, level, &data);
    error = GetLastError();
    put("exa[");
    put(text == NULL ? "(null)" : text);
    put("] level=");
    put_hex(level);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    for (i = 0; i < sizeof data / 4; i++) {
        touched |= (DWORD)(((DWORD *)&data)[i] != FILL) << i;
    }
    put(" touched=");
    put_hex(touched);
    if (result) {
        put(" attributes=");
        put_hex(data.attributes);
        put(" size=");
        put_hex(data.size_high);
        put(":");
        put_hex(data.size_low);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE file;
    DWORD written, times[6], i, same = 1;
    ATTRIBUTES data;
    static const unsigned short NAME[] = {'a', 't', 't', 'r', 'e', 'x', '.', 't', 'm', 'p', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("attrex: start\r\n");
    DeleteFileA("attrex.tmp");
    RemoveDirectoryA("attrex.dir");
    look("attrex.tmp", 0);
    file = CreateFileA("attrex.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_NEW, 0x80, NULL);
    WriteFile(file, "hello", 5, &written, NULL);
    look("attrex.tmp", 0);
    CloseHandle(file);
    CreateDirectoryA("attrex.dir", NULL);
    look("attrex.tmp", 0);
    look("ATTREX.TMP", 0);
    look(".\\attrex.tmp", 0);
    look("./attrex.tmp", 0);
    look("attrex.dir", 0);
    look("attrex.dir\\", 0);
    look("attrex.dir\\..\\attrex.tmp", 0);
    look("attrex.tmp\\", 0);
    look("attrex.tmp\\inside", 0);
    look("attrex.none", 0);
    look("attrex.none\\inside", 0);
    look("attrex.*", 0);
    look("attrex.t?p", 0);
    look("", 0);
    look("C:\\", 0);
    look("C:\\Windows", 0);
    look("Q:\\attrex", 0);
    look("attrex.tmp", 1);
    look("attrex.none", 1);
    look("attrex.tmp", 0xFFFFFFFFu);
    look_ansi("attrex.tmp", 0);
    look_ansi("attrex.dir", 0);
    look_ansi("attrex.dir\\", 0);
    look_ansi("attrex.tmp\\", 0);
    look_ansi("attrex.none", 0);
    look_ansi("attrex.none\\inside", 0);
    look_ansi("attrex.*", 0);
    look_ansi("", 0);
    look_ansi(NULL, 0);
    look_ansi("attrex.tmp", 1);
    look_ansi(NULL, 1);
    SetFileAttributesA("attrex.tmp", 3);
    look("attrex.tmp", 0);
    SetFileAttributesA("attrex.tmp", 0x80);
    SetLastError(MARK);
    line("null.exists", (DWORD)PathFileExistsW(NULL));
    line("null.exists.error", GetLastError());
    SetLastError(MARK);
    line("null.ex", (DWORD)GetFileAttributesExW(NULL, 0, &data));
    line("null.ex.error", GetLastError());
    GetFileAttributesExW(NAME, 0, &data);
    file = CreateFileA("attrex.tmp", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0x80, NULL);
    SetLastError(MARK);
    line("time", (DWORD)GetFileTime(file, &times[0], &times[2], &times[4]));
    line("time.error", GetLastError());
    CloseHandle(file);
    /* 作った時刻と書いた時刻だけを比べる (読んだ時刻は開くと進む設定がある)。 */
    for (i = 0; i < 6; i++) {
        if (i != 2 && i != 3 && times[i] != data.times[i]) {
            same = 0;
        }
    }
    line("time.same", same);
    DeleteFileA("attrex.tmp");
    RemoveDirectoryA("attrex.dir");
    put("attrex: exit\r\n");
    ExitProcess(42);
}
