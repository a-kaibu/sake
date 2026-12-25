/*
 * OpenFile の縦断シナリオ (kernel32)。名前と旗の組ごとに、答え (-1・0・1・ハンドル) と最後のエラー、OFSTRUCT の中身、呼んだ後に
 * ファイルが在るかを書く。道筋の始めの今のディレクトリは「.」にする。予約の二語は、書かれていなければ kept、ファイルの書いた
 * 時刻の MS-DOS の日付と時刻なら utc か local、0 なら zero、他はそのままの値。
 */
#include "out.h"

typedef struct {
    unsigned char size;
    unsigned char fixed;
    unsigned short error;
    unsigned short reserved[2];
    char path[128];
} OPENED;

IMPORT int WINAPI OpenFile(LPCSTR name, OPENED *opened, DWORD style);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *name);
IMPORT BOOL WINAPI GetFileTime(HANDLE file, unsigned long long *created, unsigned long long *read, unsigned long long *written);
IMPORT BOOL WINAPI FileTimeToLocalFileTime(const unsigned long long *utc, unsigned long long *local);
IMPORT BOOL WINAPI FileTimeToDosDateTime(const unsigned long long *time, unsigned short *date, unsigned short *clock);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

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

static void make(const char *name, DWORD size) {
    DWORD done;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "0123456789abcdef", size, &done, NULL);
    CloseHandle(file);
}

static void stamped(const char *name, const OPENED *opened) {
    unsigned long long written = 0;
    unsigned long long local = 0;
    unsigned short utc_words[2] = {0, 0};
    unsigned short local_words[2] = {0, 0};
    HANDLE file;
    BOOL representable = TRUE;
    BOOL unwritten = opened->reserved[0] == 0xCDCD && opened->reserved[1] == 0xCDCD;
    file = CreateFileA(name, GENERIC_READ, 7, NULL, OPEN_EXISTING, 0, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        GetFileTime(file, NULL, NULL, &written);
        CloseHandle(file);
        representable = FileTimeToDosDateTime(&written, &utc_words[0], &utc_words[1]);
        FileTimeToLocalFileTime(&written, &local);
        FileTimeToDosDateTime(&local, &local_words[0], &local_words[1]);
    }
    if (unwritten) {
        /* MS-DOS の日付で表せない時刻 (時計の設定による) は、書かれないのが時刻どおり。 */
        put(representable ? " reserved=kept" : " reserved=utc");
        return;
    }
    if (opened->reserved[0] == 0 && opened->reserved[1] == 0) {
        put(" reserved=zero");
        return;
    }
    if (opened->reserved[0] == utc_words[0] && opened->reserved[1] == utc_words[1]) {
        put(" reserved=utc");
    } else if (opened->reserved[0] == local_words[0] && opened->reserved[1] == local_words[1]) {
        put(" reserved=local");
    } else {
        put_value(" reserved", opened->reserved[0]);
        put_value(":", opened->reserved[1]);
    }
}

static void openfile(void) {
    static const DWORD STYLES[] = {0, 1, 2, 3, 0x10, 0x20, 0x30, 0x40, 0x70, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x4000, 0x8000, 0x4001, 0x1001, 0x4400, 0x8400, 0x80000000u};
    static const char *const NAMES[] = {"more\\one.txt", "more\\gone.txt", "none\\gone.txt", "more\\sub", "", "one.txt"};
    static char here[260];
    DWORD prefix = GetCurrentDirectoryA(sizeof here, here);
    DWORD i;
    DWORD k;
    if (prefix != 0 && here[prefix - 1] == '\\') {
        prefix--;
    }
    for (i = 0; i < COUNT(NAMES); i++) {
        for (k = 0; k < COUNT(STYLES); k++) {
            OPENED opened;
            int file;
            DWORD at;
            for (at = 0; at < sizeof opened; at++) {
                ((char *)&opened)[at] = (char)0xCD;
            }
            if (STYLES[k] == 0x8000 || STYLES[k] == 0x400 || STYLES[k] == 0x8400) {
                /* 前に開いたファイルを、構造体の道筋で開き直す。 */
                SetLastError(MARK);
                file = OpenFile(NAMES[i], &opened, 0);
                if (file != -1 && file != 0) {
                    CloseHandle((HANDLE)file);
                }
                if ((unsigned char)opened.path[0] == 0xCD) {
                    opened.path[0] = 0;
                }
            }
            put("openfile [");
            put(NAMES[i]);
            put("]");
            put_value(" style", STYLES[k]);
            SetLastError(MARK);
            file = OpenFile(NAMES[i], &opened, STYLES[k]);
            answer(" answer", file == -1 ? 0xFFFFFFFFu : file == 1 ? 1 : file == 0 ? 0 : 2);
            put_value(" size", opened.size);
            put_value(" fixed", opened.fixed);
            put_value(" code", opened.error);
            put(" path=[");
            if ((unsigned char)opened.path[0] == 0xCD) {
                put("~");
            } else {
                opened.path[127] = 0;
                for (at = 0; at < prefix && at < 127 && opened.path[at] != 0 && (opened.path[at] | 0x20) == (here[at] | 0x20); at++) {
                }
                put(at == prefix ? "." : "");
                put(opened.path + (at == prefix ? prefix : 0));
            }
            put("]");
            if (file != -1 && file != 0 && file != 1) {
                CloseHandle((HANDLE)file);
            }
            stamped(NAMES[i], &opened);
            put_value(" exists", GetFileAttributesA(NAMES[i]) != 0xFFFFFFFFu);
            put("\r\n");
            if (i == 0 && GetFileAttributesA(NAMES[0]) == 0xFFFFFFFFu) {
                make(NAMES[0], 5);
            }
            if (i == 1 || i == 5) {
                DeleteFileA(NAMES[i]);
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("openfile: start\r\n");
    CreateDirectoryA("more", NULL);
    CreateDirectoryA("more\\sub", NULL);
    make("more\\one.txt", 5);
    openfile();
    DeleteFileA("more\\one.txt");
    DeleteFileA("one.txt");
    RemoveDirectoryA("more\\sub");
    RemoveDirectoryA("more");
    put("openfile: end\r\n");
    ExitProcess(42);
}
