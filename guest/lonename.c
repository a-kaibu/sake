/*
 * 対になっていないサロゲートを含む名前の W 版のファイルの関数 (kernel32 の CreateFileW・GetFileAttributesW・
 * CreateDirectoryW・SetCurrentDirectoryW・DeleteFileW・RemoveDirectoryW) の縦断シナリオ。NTFS は名前を UTF-16 の
 * 単位の並びのまま持つので、W 版の名前は UTF-16 として正しくない並び (上位だけ・下位だけ・逆の順の組) も一つの
 * 名前になる。sake はその名前を UTF-16 のまま (記憶域へは WTF-8 で) 渡す。
 *
 * - 上位のサロゲートだけを含む名前のファイルを作り、書き、読み戻す。大文字にした名前は同じファイル (表はサロゲートを
 *   写さない)。下位のサロゲートの名前、対の片方だけの名前、組の名前は別のファイル。
 * - 逆の順の組 (下位の後の上位) の名前は、組 (正しい補助面の文字) の名前と別のファイル。
 * - 下位のサロゲートで終わるディレクトリを作り、そこへ移って相対名でファイルを作り、戻って道筋で確かめる。
 * - サロゲートの名前のファイルがあるディレクトリでも、FindFirstFileA は合う ASCII の名前だけを返す。
 * - 消す。消した名前はもう無い。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesW(const unsigned short *name);
IMPORT HANDLE WINAPI CreateFileW(const unsigned short *name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CreateDirectoryW(const unsigned short *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const unsigned short *name);
IMPORT BOOL WINAPI DeleteFileW(const unsigned short *name);
IMPORT BOOL WINAPI SetCurrentDirectoryW(const unsigned short *name);

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    char name[260];
    char alternate[14];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FIND_DATA *data);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);

#define OPEN_ALWAYS 4u
#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)

/* lndir\a<D800>.txt (上位のサロゲートだけ) */
static const unsigned short HIGH_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'a', 0xD800, '.', 't', 'x', 't', 0};
/* LNDIR\A<D800>.TXT (大文字) */
static const unsigned short HIGH_UPPER[] = {'L', 'N', 'D', 'I', 'R', '\\', 'A', 0xD800, '.', 'T', 'X', 'T', 0};
/* lndir\a<DC00>.txt (下位のサロゲートだけ) */
static const unsigned short LOW_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'a', 0xDC00, '.', 't', 'x', 't', 0};
/* lndir\a<D83D>.txt (組の上位だけ) */
static const unsigned short HALF_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'a', 0xD83D, '.', 't', 'x', 't', 0};
/* lndir\a<D83D DE00>.txt (組: U+1F600) */
static const unsigned short PAIR_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'a', 0xD83D, 0xDE00, '.', 't', 'x', 't', 0};
/* lndir\a<DE00 D83D>.txt (逆の順の組: 対にならない二つ) */
static const unsigned short REVERSED_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'a', 0xDE00, 0xD83D, '.', 't', 'x', 't', 0};
/* lndir\d<DBFF> (下位で終わるディレクトリ。上位のサロゲートで終わる) */
static const unsigned short DIR_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'd', 0xDBFF, 0};
/* lndir\D<DBFF> (大文字) */
static const unsigned short DIR_UPPER[] = {'L', 'N', 'D', 'I', 'R', '\\', 'D', 0xDBFF, 0};
/* x<DFFF>.txt (移った先での相対名) */
static const unsigned short INNER_NAME[] = {'x', 0xDFFF, '.', 't', 'x', 't', 0};
/* lndir\d<DBFF>\x<DFFF>.txt */
static const unsigned short INNER_PATH[] = {'l', 'n', 'd', 'i', 'r', '\\', 'd', 0xDBFF, '\\', 'x', 0xDFFF, '.', 't', 'x', 't', 0};
/* ..\.. */
static const unsigned short UP_TWO[] = {'.', '.', '\\', '.', '.', 0};
/* lndir\plain.dat */
static const unsigned short PLAIN_NAME[] = {'l', 'n', 'd', 'i', 'r', '\\', 'p', 'l', 'a', 'i', 'n', '.', 'd', 'a', 't', 0};
/* lndir */
static const unsigned short LNDIR[] = {'l', 'n', 'd', 'i', 'r', 0};

static void attributes(const char *name, const unsigned short *path) {
    DWORD answer;
    SetLastError(MARK);
    answer = GetFileAttributesW(path);
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void answer(const char *name, BOOL result) {
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* `path` を `how` で開き、`text` があれば書き、読めれば読んだ中身を出す。 */
static void open_file(const char *name, const unsigned short *path, DWORD access, DWORD how, const char *text) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileW(path, access, 0, NULL, how, 0x80u, NULL);
    put(name);
    put(" opened=");
    put_hex(file != INVALID);
    put(" error=");
    put_hex(GetLastError());
    if (file != INVALID) {
        DWORD done = 0;
        if (text != NULL) {
            WriteFile(file, text, length(text), &done, NULL);
            put(" wrote=");
            put_hex(done);
        }
        if (access & GENERIC_READ) {
            char buffer[16];
            DWORD i;
            ReadFile(file, buffer, sizeof buffer, &done, NULL);
            put(" read=");
            for (i = 0; i < done; i++) {
                char one[2];
                one[0] = buffer[i];
                one[1] = 0;
                put(one);
            }
        }
        CloseHandle(file);
    }
    put("\r\n");
}

static void find_all(const char *name, const char *pattern) {
    FIND_DATA data;
    HANDLE found;
    SetLastError(MARK);
    found = FindFirstFileA(pattern, &data);
    put(name);
    put(" found=");
    put_hex(found != INVALID);
    put(" error=");
    put_hex(GetLastError());
    if (found != INVALID) {
        do {
            put(" ");
            put(data.name);
        } while (FindNextFileA(found, &data));
        FindClose(found);
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lonename: start\r\n");
    SetLastError(MARK);
    answer("mkdir.lndir", CreateDirectoryW(LNDIR, NULL));

    open_file("open.high_new", HIGH_NAME, GENERIC_WRITE, CREATE_NEW, "lone");
    attributes("attr.high", HIGH_NAME);
    attributes("attr.high_upper", HIGH_UPPER);
    attributes("attr.low", LOW_NAME);
    attributes("attr.half", HALF_NAME);
    attributes("attr.pair", PAIR_NAME);
    open_file("open.high_read", HIGH_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.upper_read", HIGH_UPPER, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.upper_new", HIGH_UPPER, GENERIC_WRITE, CREATE_NEW, NULL);
    open_file("open.low_missing", LOW_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.low_new", LOW_NAME, GENERIC_WRITE, CREATE_NEW, "low");
    open_file("open.low_read", LOW_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.high_again", HIGH_NAME, GENERIC_READ, OPEN_EXISTING, NULL);

    open_file("open.pair_new", PAIR_NAME, GENERIC_WRITE, CREATE_NEW, "pair");
    open_file("open.reversed_missing", REVERSED_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.reversed_new", REVERSED_NAME, GENERIC_WRITE, CREATE_NEW, "rev");
    open_file("open.pair_read", PAIR_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    open_file("open.reversed_read", REVERSED_NAME, GENERIC_READ, OPEN_EXISTING, NULL);
    attributes("attr.half_after", HALF_NAME);

    SetLastError(MARK);
    answer("mkdir.lone_dir", CreateDirectoryW(DIR_NAME, NULL));
    SetLastError(MARK);
    answer("mkdir.lone_again", CreateDirectoryW(DIR_UPPER, NULL));
    attributes("attr.lone_dir", DIR_UPPER);
    SetLastError(MARK);
    answer("cd.lone_dir", SetCurrentDirectoryW(DIR_UPPER));
    open_file("open.inner_new", INNER_NAME, GENERIC_WRITE, CREATE_NEW, "in");
    SetLastError(MARK);
    answer("cd.back", SetCurrentDirectoryW(UP_TWO));
    attributes("attr.inner", INNER_PATH);
    open_file("open.inner_read", INNER_PATH, GENERIC_READ, OPEN_EXISTING, NULL);

    open_file("open.plain_new", PLAIN_NAME, GENERIC_WRITE, CREATE_NEW, "plain");
    find_all("find.dat", "lndir\\*.dat");
    find_all("find.none", "lndir\\*.zzz");

    SetLastError(MARK);
    answer("rmdir.lone_full", RemoveDirectoryW(DIR_NAME));
    SetLastError(MARK);
    answer("del.inner", DeleteFileW(INNER_PATH));
    SetLastError(MARK);
    answer("rmdir.lone", RemoveDirectoryW(DIR_UPPER));
    attributes("attr.lone_dir_gone", DIR_NAME);
    SetLastError(MARK);
    answer("del.high", DeleteFileW(HIGH_UPPER));
    attributes("attr.high_gone", HIGH_NAME);
    attributes("attr.low_kept", LOW_NAME);
    SetLastError(MARK);
    answer("del.high_again", DeleteFileW(HIGH_NAME));
    SetLastError(MARK);
    answer("del.low", DeleteFileW(LOW_NAME));
    SetLastError(MARK);
    answer("del.pair", DeleteFileW(PAIR_NAME));
    SetLastError(MARK);
    answer("del.reversed", DeleteFileW(REVERSED_NAME));
    SetLastError(MARK);
    answer("del.plain", DeleteFileW(PLAIN_NAME));
    SetLastError(MARK);
    answer("rmdir.lndir", RemoveDirectoryW(LNDIR));
    put("lonename: exit\r\n");
    ExitProcess(42);
}
