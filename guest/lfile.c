/*
 * 16 ビットの Windows から残るファイルの関数 (kernel32 の _lopen・_lcreat・_lclose・_lread・_hread・_lwrite・_hwrite・
 * _llseek) の縦断シナリオ。古い自己解凍書庫とエンジンがこの組でファイルを読み書きする。
 *
 * - _lopen: 権利 (下の 2 ビット) と共有 (0x70 のビット) の全ての組を開き、読めるか・書けるか・共有を何に許すか (許す共有を
 *   別の CreateFileA で確かめる)。無いファイル・無いディレクトリ・ディレクトリ・読み取り専用・空の名前・使えない文字、
 *   意味の無い上のビット。
 * - _lcreat: 属性 0〜0x80、在るファイルの切り詰め、読み取り専用・隠しの先、ディレクトリ、無いディレクトリ、許す共有。
 * - _lread・_hread: 終わりまで、終わりの先、長さ 0、書くだけのハンドル、閉じたハンドル、触れないバッファ。
 * - _lwrite・_hwrite: 書く、長さ 0 (今の位置で切る・伸ばす)、読むだけのハンドル、閉じたハンドル、触れないバッファ。
 * - 触れないバッファの WriteFile・ReadFile (同じ要求なので同じエラーか) と、途中から触れないバッファ、標準出力。
 * - _llseek: 三つの起点、負の位置、知らない起点、閉じたハンドル。
 * - _lclose: 開いているハンドル、閉じたハンドル。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。終わりに作ったものを消す。
 */
#include "out.h"

typedef int HFILE;
typedef unsigned int UINT;

IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT HFILE WINAPI _lopen(LPCSTR name, int mode);
IMPORT HFILE WINAPI _lcreat(LPCSTR name, int attributes);
IMPORT HFILE WINAPI _lclose(HFILE file);
IMPORT UINT WINAPI _lread(HFILE file, void *buffer, UINT bytes);
IMPORT long WINAPI _hread(HFILE file, void *buffer, long bytes);
IMPORT UINT WINAPI _lwrite(HFILE file, const char *buffer, UINT bytes);
IMPORT long WINAPI _hwrite(HFILE file, const char *buffer, long bytes);
IMPORT LONG WINAPI _llseek(HFILE file, LONG offset, int origin);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);

#define PAGE_GUARD 0x100u
#define MARK 1234u
#define BAD (-1)
#define UNTOUCHABLE ((char *)0x10u)

static char buffer[32];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 呼び出しの答えと最後のエラー。 */
static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void make(const char *name, const char *text) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(file, text, length(text), &done, NULL);
    CloseHandle(file);
}

/* 長さと最初の 32 バイトまでの中身。 */
static void content(const char *label, const char *name) {
    DWORD done = 0;
    DWORD i;
    unsigned char bytes[32];
    HANDLE file = CreateFileA(name, GENERIC_READ, 1u | 2u | 4u, NULL, OPEN_EXISTING, 0x80u, NULL);
    put(label);
    put_value(" size", GetFileSize(file, NULL));
    ReadFile(file, bytes, sizeof bytes, &done, NULL);
    CloseHandle(file);
    put(" bytes=");
    for (i = 0; i < done; i++) {
        char one[2];
        one[0] = (char)(bytes[i] == 0 ? '.' : bytes[i]);
        one[1] = 0;
        put(one);
    }
    put("\r\n");
}

/* `file` を開いたまま、同じ名前を全てを許す共有で開けるか (許さなければ最後のエラー)。 */
static void second(const char *label, const char *name, DWORD access) {
    HANDLE again;
    SetLastError(MARK);
    again = CreateFileA(name, access, 1u | 2u | 4u, NULL, OPEN_EXISTING, 0x80u, NULL);
    put(label);
    if (again == (HANDLE)0xFFFFFFFFu) {
        put_hex(GetLastError());
    } else {
        put("open");
        CloseHandle(again);
    }
}

static void shares(const char *name) {
    second(" share.read=", name, GENERIC_READ);
    second(" share.write=", name, GENERIC_WRITE);
    /* 消すには、開いているハンドルが削除の共有を許す必要がある。 */
    SetLastError(MARK);
    put_value(" delete", (DWORD)DeleteFileA(name));
    put_value(" error", GetLastError());
}

static void open_mode(int mode) {
    HFILE file;
    DWORD error;
    make("l.tmp", "0123456789");
    SetLastError(MARK);
    file = _lopen("l.tmp", mode);
    error = GetLastError();
    put_value("lopen.mode", (DWORD)mode);
    put_value(" opened", file != BAD);
    put_value(" error", error);
    if (file != BAD) {
        SetLastError(MARK);
        put_value(" read", _lread(file, buffer, 1));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" write", _lwrite(file, "w", 1));
        put_value(" error", GetLastError());
        shares("l.tmp");
        _lclose(file);
    }
    put("\r\n");
}

static void open_name(const char *label, const char *name, int mode) {
    HFILE file;
    SetLastError(MARK);
    file = _lopen(name, mode);
    answer(label, file == BAD ? (DWORD)BAD : 1u);
    if (file != BAD) {
        _lclose(file);
    }
}

static void opens(void) {
    static const int uppers[] = {0x04, 0x08, 0x80, 0x100, 0x1000, 0x4000, 0x8000};
    int mode;
    DWORD i;
    for (mode = 0; mode < 0x80; mode += (mode & 3) == 3 ? 13 : 1) {
        open_mode(mode);
    }
    for (i = 0; i < sizeof uppers / sizeof uppers[0]; i++) {
        open_mode(uppers[i]);
    }
    CreateDirectoryA("l.dir", NULL);
    open_name("lopen.missing", "nothing.tmp", 0);
    open_name("lopen.missing_dir", "nodir\\nothing.tmp", 0);
    open_name("lopen.dir", "l.dir", 0);
    open_name("lopen.dir_write", "l.dir", 1);
    open_name("lopen.empty", "", 0);
    open_name("lopen.invalid", "a|b", 0);
    open_name("lopen.case", "L.TMP", 0);
    SetFileAttributesA("l.tmp", 1u);
    open_name("lopen.readonly_read", "l.tmp", 0);
    open_name("lopen.readonly_write", "l.tmp", 1);
    open_name("lopen.readonly_both", "l.tmp", 2);
    SetFileAttributesA("l.tmp", 0x80u);
}

static void create(const char *label, const char *name, int attributes) {
    HFILE file;
    DWORD error;
    SetLastError(MARK);
    file = _lcreat(name, attributes);
    error = GetLastError();
    put(label);
    put_value(" opened", file != BAD);
    put_value(" error", error);
    if (file != BAD) {
        SetLastError(MARK);
        put_value(" write", _lwrite(file, "new", 3));
        put_value(" error", GetLastError());
        _llseek(file, 0, 0);
        SetLastError(MARK);
        put_value(" read", _lread(file, buffer, 8));
        put_value(" error", GetLastError());
        shares(name);
        _lclose(file);
        put_value(" attributes", GetFileAttributesA(name));
    }
    put("\r\n");
}

static void creates(void) {
    static const int attributes[] = {0, 1, 2, 3, 4, 7, 8, 0x10, 0x20, 0x80, 0x100};
    DWORD i;
    for (i = 0; i < sizeof attributes / sizeof attributes[0]; i++) {
        put_value("lcreat.attributes", (DWORD)attributes[i]);
        create("", "c.tmp", attributes[i]);
        SetFileAttributesA("c.tmp", 0x80u);
        DeleteFileA("c.tmp");
    }
    make("c.tmp", "0123456789");
    create("lcreat.over", "c.tmp", 0);
    content("lcreat.over.content", "c.tmp");
    SetFileAttributesA("c.tmp", 1u);
    create("lcreat.over_readonly", "c.tmp", 0);
    SetFileAttributesA("c.tmp", 2u);
    create("lcreat.over_hidden", "c.tmp", 0);
    create("lcreat.over_hidden_as_hidden", "c.tmp", 2);
    SetFileAttributesA("c.tmp", 0x80u);
    create("lcreat.dir", "l.dir", 0);
    create("lcreat.missing_dir", "nodir\\c.tmp", 0);
    create("lcreat.empty", "", 0);
}

static void reads(void) {
    HFILE file;
    make("r.tmp", "abcdef");
    file = _lopen("r.tmp", 0);
    SetLastError(MARK);
    answer("lread.part", _lread(file, buffer, 4));
    SetLastError(MARK);
    answer("hread.rest", (DWORD)_hread(file, buffer, 32));
    line("hread.rest.first", (unsigned char)buffer[0]);
    SetLastError(MARK);
    answer("lread.end", _lread(file, buffer, 4));
    SetLastError(MARK);
    answer("lread.zero", _lread(file, buffer, 0));
    SetLastError(MARK);
    answer("lread.null_zero", _lread(file, NULL, 0));
    _llseek(file, 0, 0);
    SetLastError(MARK);
    answer("lread.untouchable", _lread(file, UNTOUCHABLE, 4));
    SetLastError(MARK);
    answer("hread.untouchable", (DWORD)_hread(file, UNTOUCHABLE, 4));
    SetLastError(MARK);
    answer("lread.after_untouchable", (DWORD)_llseek(file, 0, 1));
    SetLastError(MARK);
    answer("lwrite.on_reader", _lwrite(file, "x", 1));
    SetLastError(MARK);
    answer("lwrite.zero_on_reader", _lwrite(file, "x", 0));
    SetLastError(MARK);
    answer("hwrite.on_reader", (DWORD)_hwrite(file, "x", 1));
    SetLastError(MARK);
    answer("lclose.open", (DWORD)_lclose(file));
    SetLastError(MARK);
    answer("lclose.closed", (DWORD)_lclose(file));
    SetLastError(MARK);
    answer("lread.closed", _lread(file, buffer, 4));
    SetLastError(MARK);
    answer("lread.closed_zero", _lread(file, buffer, 0));
    SetLastError(MARK);
    answer("lwrite.closed", _lwrite(file, "x", 1));
    SetLastError(MARK);
    answer("lwrite.closed_zero", _lwrite(file, "x", 0));
    SetLastError(MARK);
    answer("llseek.closed", (DWORD)_llseek(file, 0, 0));
}

/* 触れないバッファと、最初の 2 バイトだけが触れるバッファと、`guarded` なら見張りのページのバッファ (二回目は見張りの外れた後) の
   WriteFile。書き溜めの効いたファイル (何度も書いた標準出力) では、Windows は見張りに触れた後で書き直して成功するので、
   見張りは開いたばかりのファイルだけで測る。 */
static void untouchable(const char *label, HANDLE file, BOOL guarded) {
    char *page = VirtualAlloc(NULL, 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    DWORD done = MARK;
    DWORD result;
    DWORD error;
    SetLastError(MARK);
    result = (DWORD)WriteFile(file, UNTOUCHABLE, 4, &done, NULL);
    error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put_value(" done", done);
    put("\r\n");
    done = MARK;
    SetLastError(MARK);
    result = (DWORD)WriteFile(file, page + 4094, 4, &done, NULL);
    error = GetLastError();
    put(label);
    put_value(".across result", result);
    put_value(" error", error);
    put_value(" done", done);
    put("\r\n");
    if (!guarded) {
        return;
    }
    for (error = 0; error < 4096; error++) {
        page[error] = 'g';
    }
    VirtualProtect(page, 4096, PAGE_READWRITE | PAGE_GUARD, &done);
    done = MARK;
    SetLastError(MARK);
    result = (DWORD)WriteFile(file, page, 4, &done, NULL);
    error = GetLastError();
    put(label);
    put_value(".guarded result", result);
    put_value(" error", error);
    put_value(" done", done);
    SetLastError(MARK);
    result = (DWORD)WriteFile(file, page, 0, &done, NULL);
    put_value(" again", result);
    put_value(" error", GetLastError());
    put_value(" done", done);
    put("\r\n");
    VirtualFree(page, 0, MEM_RELEASE);
}

static void writes(void) {
    HFILE file = _lcreat("w.tmp", 0);
    SetLastError(MARK);
    answer("lwrite.five", _lwrite(file, "ABCDE", 5));
    SetLastError(MARK);
    answer("hwrite.five", (DWORD)_hwrite(file, "FGHIJ", 5));
    SetLastError(MARK);
    answer("llseek.start", (DWORD)_llseek(file, 4, 0));
    SetLastError(MARK);
    answer("lwrite.zero_cuts", _lwrite(file, "x", 0));
    content("lwrite.zero_cuts.content", "w.tmp");
    SetLastError(MARK);
    answer("llseek.beyond", (DWORD)_llseek(file, 3, 2));
    SetLastError(MARK);
    answer("hwrite.zero_grows", (DWORD)_hwrite(file, NULL, 0));
    content("hwrite.zero_grows.content", "w.tmp");
    SetLastError(MARK);
    answer("llseek.current", (DWORD)_llseek(file, -2, 1));
    SetLastError(MARK);
    answer("llseek.negative", (DWORD)_llseek(file, -1, 0));
    SetLastError(MARK);
    answer("llseek.negative_current", (DWORD)_llseek(file, -100, 1));
    SetLastError(MARK);
    answer("llseek.origin_three", (DWORD)_llseek(file, 1, 3));
    SetLastError(MARK);
    answer("llseek.origin_minus", (DWORD)_llseek(file, 1, -1));
    SetLastError(MARK);
    answer("llseek.where", (DWORD)_llseek(file, 0, 1));
    SetLastError(MARK);
    answer("lwrite.untouchable", _lwrite(file, UNTOUCHABLE, 4));
    SetLastError(MARK);
    answer("hwrite.untouchable", (DWORD)_hwrite(file, UNTOUCHABLE, 4));
    untouchable("writefile", (HANDLE)(DWORD)file, TRUE);
    untouchable("writefile.stdout", out, FALSE);
    content("untouchable.content", "w.tmp");
    _lclose(file);
    file = _lopen("w.tmp", 1);
    SetLastError(MARK);
    answer("lread.on_writer", _lread(file, buffer, 4));
    SetLastError(MARK);
    answer("lread.zero_on_writer", _lread(file, buffer, 0));
    _lclose(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lfile: start\r\n");
    opens();
    creates();
    reads();
    writes();
    DeleteFileA("l.tmp");
    DeleteFileA("c.tmp");
    DeleteFileA("r.tmp");
    DeleteFileA("w.tmp");
    RemoveDirectoryA("l.dir");
    put("lfile: end\r\n");
    ExitProcess(42);
}
