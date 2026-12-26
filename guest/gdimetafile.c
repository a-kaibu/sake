/*
 * ファイルへ書くメタファイル (WMF と EMF): ファイルができる時、記録の間の共有と大きさ、閉じた後の中身。
 *
 * 「形.名前=値 最後のエラー」を出す。呼ぶ前の最後のエラーは 7777。ハンドルの数値は出さず、開けたかだけを出す。ファイルの中身は 16 進。
 */
#include "out.h"

typedef void *HDC;
typedef void *HMETA;
typedef unsigned char BYTE;
typedef struct {
    LONG x, y;
} POINT;
IMPORT HDC WINAPI CreateMetaFileA(LPCSTR file);
IMPORT HDC WINAPI CreateMetaFileW(const unsigned short *file);
IMPORT HMETA WINAPI CloseMetaFile(HDC dc);
IMPORT BOOL WINAPI DeleteMetaFile(HMETA meta);
IMPORT HDC WINAPI CreateEnhMetaFileA(HDC reference, LPCSTR file, const void *frame, LPCSTR description);
IMPORT HDC WINAPI CreateEnhMetaFileW(HDC reference, const unsigned short *file, const void *frame, const unsigned short *description);
IMPORT HMETA WINAPI CloseEnhMetaFile(HDC dc);
IMPORT BOOL WINAPI DeleteEnhMetaFile(HMETA meta);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT DWORD WINAPI GetObjectType(void *object);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);
IMPORT DWORD WINAPI GetFileSize(HANDLE file, DWORD *high);

#define GENERIC_READ_ 0x80000000u
#define GENERIC_WRITE_ 0x40000000u

static BYTE data[4096];

static void number(LONG value) {
    char text[13];
    int at = 12;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10u);
        rest /= 10u;
    } while (rest != 0);
    if (value < 0) {
        text[--at] = '-';
    }
    put(text + at);
}

static void report(const char *form, const char *name, LONG value) {
    DWORD error = GetLastError();
    put(form);
    put(".");
    put(name);
    put("=");
    number(value);
    put(" ");
    number((LONG)error);
    put("\r\n");
}

#define CALL(form, name, expression)          \
    do {                                      \
        LONG value_;                          \
        SetLastError(7777);                   \
        value_ = (LONG)(expression);          \
        report(form, name, value_);           \
    } while (0)

/* 開けたら 1 を返してすぐ閉じる。 */
static int openable(LPCSTR path, DWORD access, DWORD share) {
    HANDLE file = CreateFileA(path, access, share, NULL, 3, 0x80, NULL);
    DWORD error = GetLastError();
    if (file == (HANDLE)-1) {
        return 0;
    }
    CloseHandle(file);
    SetLastError(error);
    return 1;
}

static LONG size_of(LPCSTR path) {
    HANDLE file = CreateFileA(path, GENERIC_READ_, 3, NULL, 3, 0x80, NULL);
    LONG size;
    if (file == (HANDLE)-1) {
        return -1;
    }
    size = (LONG)GetFileSize(file, NULL);
    CloseHandle(file);
    return size;
}

static void content(const char *form, const char *name, LPCSTR path) {
    HANDLE file = CreateFileA(path, GENERIC_READ_, 3, NULL, 3, 0x80, NULL);
    DWORD got = 0, i;
    put(form);
    put(".");
    put(name);
    put("=");
    if (file == (HANDLE)-1) {
        put("absent\r\n");
        return;
    }
    ReadFile(file, data, sizeof data, &got, NULL);
    CloseHandle(file);
    for (i = 0; i < got; i++) {
        char two[3];
        two[0] = "0123456789ABCDEF"[data[i] >> 4];
        two[1] = "0123456789ABCDEF"[data[i] & 15];
        two[2] = 0;
        put(two);
    }
    put("\r\n");
}

static void fill(LPCSTR path, DWORD count) {
    HANDLE file = CreateFileA(path, GENERIC_WRITE_, 0, NULL, 2, 0x80, NULL);
    DWORD written = 0, i;
    for (i = 0; i < count; i++) {
        data[i] = 0x58;
    }
    WriteFile(file, data, count, &written, NULL);
    CloseHandle(file);
}

static HDC create(int enhanced, LPCSTR path) {
    return enhanced ? CreateEnhMetaFileA(NULL, path, NULL, NULL) : CreateMetaFileA(path);
}

static HMETA close(int enhanced, HDC dc) {
    return enhanced ? CloseEnhMetaFile(dc) : CloseMetaFile(dc);
}

static BOOL discard(int enhanced, HMETA meta) {
    return enhanced ? DeleteEnhMetaFile(meta) : DeleteMetaFile(meta);
}

static void opens(const char *form, const char *when, LPCSTR path) {
    put(when);
    put("\r\n");
    CALL(form, "attributes", GetFileAttributesA(path));
    CALL(form, "size", size_of(path));
    CALL(form, "read.share3", openable(path, GENERIC_READ_, 3));
    CALL(form, "read.share1", openable(path, GENERIC_READ_, 1));
    CALL(form, "read.share2", openable(path, GENERIC_READ_, 2));
    CALL(form, "read.share7", openable(path, GENERIC_READ_, 7));
    CALL(form, "write.share3", openable(path, GENERIC_WRITE_, 3));
    CALL(form, "write.share1", openable(path, GENERIC_WRITE_, 1));
    CALL(form, "query.share0", openable(path, 0, 0));
}

/* 場面ごとの道筋: 形の字、場面の名前、拡張子。前の場面で GDI が持ったままのファイルが次の場面に混じらないように分ける。 */
static char path_text[32];

static LPCSTR named(int enhanced, const char *scene) {
    int at = 0;
    path_text[at++] = enhanced ? 'e' : 'w';
    path_text[at++] = '_';
    while (*scene) {
        path_text[at++] = *scene++;
    }
    path_text[at++] = '.';
    path_text[at++] = enhanced ? 'e' : 'w';
    path_text[at++] = 'm';
    path_text[at++] = 'f';
    path_text[at] = 0;
    SetFileAttributesA(path_text, 0x80);
    DeleteFileA(path_text);
    return path_text;
}

static void measured(const char *form, int enhanced) {
    HDC dc;
    HMETA meta;
    HANDLE held;
    LPCSTR path = named(enhanced, "main");

    SetLastError(7777);
    dc = create(enhanced, path);
    report(form, "create", dc != NULL);
    opens(form, "recording", path);
    CALL(form, "delete.recording", DeleteFileA(path));
    CALL(form, "move", MoveToEx(dc, 1, 2, NULL));
    CALL(form, "line", LineTo(dc, 30, 40));
    SetLastError(7777);
    meta = close(enhanced, dc);
    report(form, "close", meta != NULL);
    opens(form, "closed", path);
    content(form, "bytes", path);
    CALL(form, "delete.closed", DeleteFileA(path));
    CALL(form, "attributes.after", GetFileAttributesA(path));
    CALL(form, "discard", discard(enhanced, meta));
    opens(form, "discarded", path);
    content(form, "kept", path);

    /* 前からある長いファイル。 */
    path = named(enhanced, "existing");
    fill(path, 3000);
    SetLastError(7777);
    dc = create(enhanced, path);
    report(form, "existing.create", dc != NULL);
    SetLastError(7777);
    meta = close(enhanced, dc);
    report(form, "existing.close", meta != NULL);
    content(form, "existing.bytes", path);
    discard(enhanced, meta);

    /* 閉じずに DeleteDC する。 */
    path = named(enhanced, "abandoned");
    dc = create(enhanced, path);
    CALL(form, "deletedc", DeleteDC(dc));
    opens(form, "abandoned", path);
    content(form, "abandoned.bytes", path);

    /* 他が共有なしで開いているファイル。 */
    path = named(enhanced, "held0");
    fill(path, 5);
    held = CreateFileA(path, GENERIC_READ_, 0, NULL, 3, 0x80, NULL);
    SetLastError(7777);
    dc = create(enhanced, path);
    report(form, "held0.create", dc != NULL);
    CloseHandle(held);
    content(form, "held0.bytes", path);

    /* 他が読み書きの共有で開いているファイル。WMF は Windows では作れるが、そのときの GDI の共有を測っていないので sake は断る。EMF は作れない。 */
    if (enhanced) {
        path = named(enhanced, "held3");
        fill(path, 5);
        held = CreateFileA(path, GENERIC_READ_, 3, NULL, 3, 0x80, NULL);
        SetLastError(7777);
        dc = create(enhanced, path);
        report(form, "held3.create", dc != NULL);
        CALL(form, "held3.size", size_of(path));
        CloseHandle(held);
        content(form, "held3.bytes", path);
    }

    /* 属性の付いた前からあるファイル: 読み取り専用、隠し、システム。 */
    {
        static const DWORD marks[] = {1, 2, 4};
        static const char *const names[] = {"readonly", "hidden", "system"};
        unsigned i;
        for (i = 0; i < 3; i++) {
            path = named(enhanced, names[i]);
            fill(path, 5);
            SetFileAttributesA(path, marks[i]);
            SetLastError(7777);
            dc = create(enhanced, path);
            report(form, names[i], dc != NULL);
            CALL(form, "marked.attributes", GetFileAttributesA(path));
            content(form, "marked.bytes", path);
        }
    }
}

void entry(void) {
    static const unsigned short wide[] = {'w', '.', 'w', 'm', 'f', 0};
    HDC dc;
    out = GetStdHandle((DWORD)-11);

    measured("wmf", 0);
    measured("emf", 1);

    SetLastError(7777);
    dc = CreateMetaFileA("none\\m.wmf");
    report("wmf", "nodirectory", dc != NULL);
    SetLastError(7777);
    dc = CreateEnhMetaFileA(NULL, "none\\m.emf", NULL, NULL);
    report("emf", "nodirectory", dc != NULL);
    SetLastError(7777);
    dc = CreateMetaFileA(".");
    report("wmf", "directory", dc != NULL);
    SetLastError(7777);
    dc = CreateEnhMetaFileA(NULL, ".", NULL, NULL);
    report("emf", "directory", dc != NULL);
    SetLastError(7777);
    dc = CreateMetaFileA("a?b");
    report("wmf", "badname", dc != NULL);
    SetLastError(7777);
    dc = CreateEnhMetaFileA(NULL, "a?b", NULL, NULL);
    report("emf", "badname", dc != NULL);
    /* 断る参照の DC と逆向きの枠に、ファイルの名前を添える。 */
    {
        static const LONG backwards[4] = {300, 400, 10, 20};
        SetLastError(7777);
        dc = CreateEnhMetaFileA((HDC)0x1234, named(1, "badreference"), NULL, NULL);
        report("emf", "badreference", dc != NULL);
        CALL("emf", "badreference.attributes", GetFileAttributesA("e_badreference.emf"));
        named(1, "badframe");
        SetLastError(7777);
        dc = CreateEnhMetaFileA(NULL, "e_badframe.emf", backwards, NULL);
        report("emf", "badframe", dc != NULL);
        CALL("emf", "badframe.attributes", GetFileAttributesA("e_badframe.emf"));
    }
    /* メモリの EMF の DC の DeleteDC。 */
    dc = CreateEnhMetaFileA(NULL, NULL, NULL, NULL);
    CALL("memory", "deletedc", DeleteDC(dc));
    CALL("memory", "type.after", GetObjectType(dc));
    CALL("memory", "close.after", CloseEnhMetaFile(dc) != NULL);

    DeleteFileA("w.wmf");
    SetLastError(7777);
    dc = CreateMetaFileW(wide);
    report("wmf", "wide", dc != NULL);
    CALL("wmf", "wide.close", CloseMetaFile(dc) != NULL);
    content("wmf", "wide.bytes", "w.wmf");

    ExitProcess(42);
}
