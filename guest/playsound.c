/*
 * winmm の PlaySoundA/W と sndPlaySoundA/W の答え・最後のエラー・戻るまでの時間・鳴っている間の扱いを測るゲスト。
 *
 * 時間は、音の長さ (0.5 秒) を待ったか (400 ms 以上) だけを書く。
 * 成功した呼び出しの最後のエラーは、winmm が同じ音を覚えているかで変わるので、ファイルが無いことを表す 2 の他は書かない。
 */
#include "winmm.h"
#include "out.h"

#define SND_SYNC 0x0000u
#define SND_ASYNC 0x0001u
#define SND_NODEFAULT 0x0002u
#define SND_MEMORY 0x0004u
#define SND_LOOP 0x0008u
#define SND_NOSTOP 0x0010u
#define SND_PURGE 0x0040u
#define SND_APPLICATION 0x0080u
#define SND_NOWAIT 0x2000u
#define SND_ALIAS 0x10000u
#define SND_ALIAS_ID 0x110000u
#define SND_FILENAME 0x20000u
#define SND_RESOURCE 0x40004u

IMPORT BOOL WINAPI PlaySoundA(const char *name, HANDLE module, DWORD flags);
IMPORT BOOL WINAPI PlaySoundW(const WORD *name, HANDLE module, DWORD flags);
IMPORT BOOL WINAPI sndPlaySoundA(const char *name, UINT flags);
IMPORT BOOL WINAPI sndPlaySoundW(const WORD *name, UINT flags);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE pattern);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT DWORD WINAPI GetFullPathNameA(const char *name, DWORD size, char *full, char **file);
IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, const char *path, DWORD reserved, char *type, DWORD options, DWORD access, void *security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, const char *path, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, const char *name, DWORD *reserved, DWORD *type, BYTE *data, DWORD *size);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, const char *name, DWORD reserved, DWORD type, const BYTE *data, DWORD size);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT LONG WINAPI RegDeleteKeyA(HANDLE key, const char *path);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD ms);

#define MARK 1234u
#define FRAMES 4000u
/* 鳴っている間を測る音 (4 秒)。 */
#define LONG_FRAMES 32000u

static BYTE wave[44 + FRAMES];
static BYTE longer[44 + LONG_FRAMES];

static void word32(BYTE *to, DWORD value) {
    int i;
    for (i = 0; i < 4; i++) {
        to[i] = (BYTE)(value >> (8 * i));
    }
}

static void build(void) {
    static const char head[] = "RIFF....WAVEfmt ....................data....";
    DWORD i;
    for (i = 0; i < 44; i++) {
        wave[i] = (BYTE)head[i];
    }
    word32(wave + 4, 36 + FRAMES);
    word32(wave + 16, 16);
    word32(wave + 20, 0x00010001u);
    word32(wave + 24, 8000);
    word32(wave + 28, 8000);
    word32(wave + 32, 0x00080001u);
    word32(wave + 40, FRAMES);
    for (i = 0; i < FRAMES; i++) {
        wave[44 + i] = (BYTE)((i / 20) % 2 != 0 ? 108 : 148);
    }
}

/* 長い音の見出しと中身を、短い音から作る。 */
static void stretch(void) {
    DWORD i;
    for (i = 0; i < 44; i++) {
        longer[i] = wave[i];
    }
    word32(longer + 4, 36 + LONG_FRAMES);
    word32(longer + 40, LONG_FRAMES);
    for (i = 0; i < LONG_FRAMES; i++) {
        longer[44 + i] = wave[44 + i % FRAMES];
    }
}

static void save_long(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, longer, sizeof longer, &done, NULL);
    CloseHandle(file);
}

static void save(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, wave, sizeof wave, &done, NULL);
    CloseHandle(file);
}

static DWORD started;

static void begin(const char *label) {
    put(label);
    SetLastError(MARK);
    started = GetTickCount();
}

static void report(BOOL got) {
    DWORD error = GetLastError();
    DWORD elapsed = GetTickCount() - started;
    put(" result=");
    put_hex((DWORD)got);
    if (!got || error == 2) {
        put(" error=");
        put_hex(error);
    }
    put(elapsed >= 3000 ? " waited-long\r\n" : elapsed >= 400 ? " waited\r\n" : " at-once\r\n");
}

#define CASE(label, call)                                                                                              \
    do {                                                                                                               \
        begin(label);                                                                                                  \
        report(call);                                                                                                  \
    } while (0)

static void quiet(void) {
    PlaySoundA(NULL, NULL, 0);
}

static void files(const char *label, const char *name, DWORD flags) {
    CASE(label, PlaySoundA(name, NULL, flags));
    quiet();
}

/* 鳴らしている間と、鳴り終わった後の SND_NOSTOP。 */
static void nostop(const char *label) {
    CASE(label, PlaySoundA("long.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP));
}

/* 鳴らして少し待った後と、`then` の呼び出しの後の SND_NOSTOP。 */
static void playing(const char *label, DWORD flags, const char *then, DWORD then_flags) {
    CASE(label, PlaySoundA("long.wav", NULL, flags));
    Sleep(500);
    CASE("  then", PlaySoundA(then, NULL, then_flags));
    Sleep(500);
    nostop("  nostop");
    quiet();
    Sleep(500);
}

#define SCHEMES "AppEvents\\Schemes\\Apps\\"
#define HKCU ((HANDLE)(DWORD_PTR)0x80000001u)

typedef struct {
    const char *path;
    char value[300];
    DWORD size;
    DWORD type;
    LONG found;
} Saved;

static void set_sound(const char *path, const char *file) {
    HANDLE key = NULL;
    DWORD size = 0;
    while (file[size] != 0) {
        size++;
    }
    RegCreateKeyExA(HKCU, path, 0, NULL, 0, 0xF003Fu, NULL, &key, NULL);
    RegSetValueExA(key, NULL, 0, 1, (const BYTE *)file, size + 1);
    RegCloseKey(key);
}

static void keep(Saved *saved, const char *path) {
    HANDLE key = NULL;
    saved->path = path;
    saved->size = sizeof saved->value;
    saved->found = RegOpenKeyExA(HKCU, path, 0, 0x20019u, &key);
    if (saved->found == 0) {
        saved->found = RegQueryValueExA(key, NULL, NULL, &saved->type, (BYTE *)saved->value, &saved->size);
        RegCloseKey(key);
    }
}

static void put_back(const Saved *saved) {
    HANDLE key = NULL;
    if (saved->found != 0) {
        RegDeleteKeyA(HKCU, saved->path);
        return;
    }
    RegCreateKeyExA(HKCU, saved->path, 0, NULL, 0, 0xF003Fu, NULL, &key, NULL);
    RegSetValueExA(key, NULL, 0, saved->type, (const BYTE *)saved->value, saved->size);
    RegCloseKey(key);
}

/* 鳴らす音の登録を、試験のために一時的に書き換えて測る。 */
static void end_line(void) {
    put("\r\n");
}

/* 実行ファイルの名前から拡張子を除いたもの。 */
static void module_stem(char *stem) {
    static char full[300];
    const char *tail = full;
    const char *next;
    char *dot = NULL;
    GetModuleFileNameA(NULL, full, sizeof full);
    for (next = full; *next != 0; next++) {
        if (*next == '\\') {
            tail = next + 1;
        }
    }
    while (*tail != 0) {
        if (*tail == '.') {
            dot = stem;
        }
        *stem++ = *tail++;
    }
    *(dot != NULL ? dot : stem) = 0;
}

static void join(char *to, const char *a, const char *b, const char *c) {
    const char *parts[3] = {a, b, c};
    int i;
    for (i = 0; i < 3; i++) {
        const char *from = parts[i];
        while (*from != 0) {
            *to++ = *from++;
        }
    }
    *to = 0;
}

static void schemes(void) {
    static char stem[100], path[300];
    static Saved fallback, asterisk;
    static char full[300];
    keep(&fallback, SCHEMES ".Default\\.Default\\.Current");
    keep(&asterisk, SCHEMES ".Default\\SystemAsterisk\\.Current");
    GetFullPathNameA("long.wav", sizeof full, full, NULL);

    set_sound(SCHEMES ".Default\\SakeSound\\.Current", full);
    files("registered", "SakeSound", SND_ALIAS);
    files("registered-noflag", "SakeSound", 0);
    files("registered-filename", "SakeSound", SND_FILENAME | SND_NODEFAULT);
    files("registered-case", "sakesound", SND_ALIAS | SND_NODEFAULT);
    set_sound(SCHEMES ".Default\\SakeShort\\.Current", "long.wav");
    files("registered-relative", "SakeShort", SND_ALIAS | SND_NODEFAULT);
    set_sound(SCHEMES ".Default\\SakeGone\\.Current", "none.wav");
    files("registered-missing-nodefault", "SakeGone", SND_ALIAS | SND_NODEFAULT);
    files("registered-missing-noflag", "SakeGone", SND_NODEFAULT);
    set_sound(SCHEMES ".Default\\SakeNone\\.Current", "");
    files("registered-empty", "SakeNone", SND_ALIAS);
    files("registered-empty-nodefault", "SakeNone", SND_ALIAS | SND_NODEFAULT);
    set_sound(SCHEMES ".Default\\short\\.Current", full);
    files("alias-before-file", "short", SND_NODEFAULT);
    set_sound(SCHEMES "playsound.exe\\SakeSound\\.Current", "short.wav");
    files("application-own", "SakeSound", SND_ALIAS | SND_APPLICATION | SND_NODEFAULT);
    files("application-only-default", "SakeShort", SND_ALIAS | SND_APPLICATION | SND_NODEFAULT);

    set_sound(SCHEMES ".Default\\.Default\\.Current", full);
    files("default-sound-missing", "none.wav", SND_FILENAME);
    files("default-sound-unknown-alias", "NoSuchAlias", SND_ALIAS);
    files("default-sound-empty-alias", "SakeNone", SND_ALIAS);
    files("default-sound-missing-registered", "SakeGone", SND_ALIAS);
    set_sound(SCHEMES ".Default\\SystemAsterisk\\.Current", full);
    files("alias-id-asterisk", (const char *)0x2A53u, SND_ALIAS_ID);
    set_sound(SCHEMES ".Default\\SystemAsterisk\\.Current", "");
    set_sound(SCHEMES ".Default\\.Default\\.Current", "");
    files("silent-missing", "none.wav", SND_FILENAME);
    files("silent-missing-async", "none.wav", SND_FILENAME | SND_ASYNC);
    files("silent-nodata", "nodata.wav", SND_FILENAME);
    files("silent-unknown-alias", "NoSuchAlias", SND_ALIAS);
    files("silent-asterisk", "SystemAsterisk", SND_ALIAS);
    files("silent-default", ".Default", SND_ALIAS);
    CASE("silent-while", PlaySoundA("long.wav", NULL, SND_FILENAME | SND_ASYNC));
    Sleep(500);
    CASE("  missing", PlaySoundA("none.wav", NULL, SND_FILENAME | SND_ASYNC));
    Sleep(500);
    nostop("  nostop");
    CASE("  stop-nostop", PlaySoundA(NULL, NULL, SND_NOSTOP));
    Sleep(500);
    nostop("  nostop-after-stop");
    quiet();

    RegDeleteKeyA(HKCU, SCHEMES ".Default\\.Default\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SystemAsterisk\\.Current");
    files("absent-missing", "none.wav", SND_FILENAME);
    files("absent-missing-async", "none.wav", SND_FILENAME | SND_ASYNC);
    files("absent-unknown-alias", "NoSuchAlias", SND_ALIAS);
    files("absent-asterisk", "SystemAsterisk", SND_ALIAS);
    files("absent-asterisk-nodefault", "SystemAsterisk", SND_ALIAS | SND_NODEFAULT);
    files("absent-empty-alias", "SakeNone", SND_ALIAS);

    /* 実行ファイルの名前 (拡張子を除く) の登録を、SND_APPLICATION が先に引くか。 */
    module_stem(stem);
    put("module=");
    put(stem);
    end_line();
    join(path, SCHEMES, stem, "\\SakeSound\\.Current");
    set_sound(path, "short.wav");
    files("application-stem", "SakeSound", SND_ALIAS | SND_APPLICATION | SND_NODEFAULT);
    files("application-stem-noflag", "SakeSound", SND_APPLICATION | SND_NODEFAULT);
    RegDeleteKeyA(HKCU, path);
    join(path, SCHEMES, stem, "\\SakeSound");
    RegDeleteKeyA(HKCU, path);
    join(path, SCHEMES, stem, "");
    RegDeleteKeyA(HKCU, path);

    put_back(&fallback);
    put_back(&asterisk);
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeSound\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeSound");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeShort\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeShort");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeGone\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeGone");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeNone\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\SakeNone");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\short\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES ".Default\\short");
    RegDeleteKeyA(HKCU, SCHEMES "playsound.exe\\SakeSound\\.Current");
    RegDeleteKeyA(HKCU, SCHEMES "playsound.exe\\SakeSound");
    RegDeleteKeyA(HKCU, SCHEMES "playsound.exe");
}

static DWORD WINAPI looping(void *unused) {
    (void)unused;
    CASE("loop-without-async", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_LOOP));
    return 0;
}

void entry(void) {
    static const WORD short_w[] = {'s', 'h', 'o', 'r', 't', '.', 'w', 'a', 'v', 0};
    static const WORD bell_w[] = {'B', 'E', 'L', 'L', 0};
    HANDLE self = GetModuleHandleA(NULL);
    HANDLE thread;
    DWORD id = 0;
    out = GetStdHandle((DWORD)-11);
    build();
    stretch();
    save_long("long.wav");
    save("short.wav");
    save("plain");
    wave[36] = '.';
    save("nodata.wav");
    wave[36] = 'd';
    line("devices", waveOutGetNumDevs() != 0);

    CASE("stop-idle", PlaySoundA(NULL, NULL, 0));
    CASE("purge-idle", PlaySoundA(NULL, NULL, SND_PURGE));
    files("file-sync", "short.wav", SND_FILENAME);
    files("file-async", "short.wav", SND_FILENAME | SND_ASYNC);
    files("noflag-sync", "short.wav", 0);
    files("noflag-noextension", "short", 0);
    files("file-noextension", "short", SND_FILENAME);
    files("file-plain", "plain", SND_FILENAME);
    files("missing-nodefault", "none.wav", SND_FILENAME | SND_NODEFAULT);
    files("missing-nodefault-async", "none.wav", SND_FILENAME | SND_NODEFAULT | SND_ASYNC);
    files("missing-default-async", "none.wav", SND_FILENAME | SND_ASYNC);
    files("noflag-missing-nodefault", "none.wav", SND_NODEFAULT);
    files("missing-default-sync", "none.wav", SND_FILENAME);
    files("nodata-nodefault", "nodata.wav", SND_FILENAME | SND_NODEFAULT);
    files("nodata-default", "nodata.wav", SND_FILENAME);
    files("empty-name", "", SND_NODEFAULT);
    files("alias-asterisk", "SystemAsterisk", SND_ALIAS | SND_ASYNC);
    files("alias-asterisk-nodefault", "SystemAsterisk", SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
    files("alias-unknown-nodefault", "NoSuchAlias", SND_ALIAS | SND_NODEFAULT);
    files("alias-unknown-async", "NoSuchAlias", SND_ALIAS | SND_ASYNC);
    files("alias-default", ".Default", SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
    files("alias-id", (const char *)0x2A53u, SND_ALIAS_ID | SND_ASYNC | SND_NODEFAULT);
    files("alias-id-unknown", (const char *)0x5A5Au, SND_ALIAS_ID | SND_ASYNC | SND_NODEFAULT);
    files("application", "short.wav", SND_APPLICATION | SND_ASYNC | SND_NODEFAULT);
    files("unknown-flag", "short.wav", SND_FILENAME | SND_ASYNC | 0x80000000u);
    files("nowait", "short.wav", SND_FILENAME | SND_ASYNC | SND_NOWAIT);

    CASE("memory-sync", PlaySoundA((const char *)wave, NULL, SND_MEMORY));
    CASE("memory-async", PlaySoundA((const char *)wave, NULL, SND_MEMORY | SND_ASYNC));
    quiet();
    files("memory-garbage-nodefault", "garbage", SND_MEMORY | SND_NODEFAULT);
    files("memory-garbage-async", "garbage", SND_MEMORY | SND_ASYNC);

    wave[36] = '.';
    files("memory-nodata", (const char *)wave, SND_MEMORY);
    wave[36] = 'd';

    CASE("resource-name", PlaySoundA("BELL", self, SND_RESOURCE));
    CASE("resource-number", PlaySoundA((const char *)7, self, SND_RESOURCE));
    CASE("resource-w", PlaySoundW(bell_w, self, SND_RESOURCE));
    files("resource-missing", "NOPE", SND_RESOURCE);
    files("resource-missing-nodefault", "NOPE", SND_RESOURCE | SND_NODEFAULT);

    CASE("wide-sync", PlaySoundW(short_w, NULL, SND_FILENAME));
    CASE("snd-a", sndPlaySoundA("short.wav", SND_SYNC));
    CASE("snd-w", sndPlaySoundW(short_w, SND_SYNC));
    CASE("snd-a-missing-nodefault", sndPlaySoundA("none.wav", SND_NODEFAULT));
    CASE("snd-a-memory", sndPlaySoundA((const char *)wave, SND_MEMORY));
    CASE("snd-a-stop", sndPlaySoundA(NULL, 0));

    playing("async-nostop", SND_FILENAME | SND_ASYNC, "long.wav", SND_FILENAME | SND_ASYNC | SND_NOSTOP);
    playing("async-nostop-missing", SND_FILENAME | SND_ASYNC, "none.wav", SND_FILENAME | SND_ASYNC | SND_NOSTOP | SND_NODEFAULT);
    playing("async-missing-nodefault", SND_FILENAME | SND_ASYNC, "none.wav", SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
    playing("async-missing-nodefault-sync", SND_FILENAME | SND_ASYNC, "none.wav", SND_FILENAME | SND_NODEFAULT);
    playing("async-nodata", SND_FILENAME | SND_ASYNC, "nodata.wav", SND_FILENAME | SND_NODEFAULT);
    playing("async-unknown-flag", SND_FILENAME | SND_ASYNC, "long.wav", SND_FILENAME | 0x80000000u);
    playing("async-empty", SND_FILENAME | SND_ASYNC, "", SND_NODEFAULT);
    playing("async-short-sync", SND_FILENAME | SND_ASYNC, "short.wav", SND_FILENAME);
    playing("loop", SND_FILENAME | SND_ASYNC | SND_LOOP, "long.wav", SND_FILENAME | SND_ASYNC | SND_NOSTOP);

    CASE("sync-long", PlaySoundA("long.wav", NULL, SND_FILENAME));
    nostop("  nostop-after-sync");
    quiet();
    Sleep(500);
    CASE("long-async", PlaySoundA("long.wav", NULL, SND_FILENAME | SND_ASYNC));
    Sleep(6000);
    nostop("  nostop-after-end");
    quiet();

    schemes();

    thread = CreateThread(NULL, 0, looping, NULL, 0, &id);
    line("loop-thread-wait", WaitForSingleObject(thread, 1500));
    CASE("loop-thread-stop", PlaySoundA(NULL, NULL, 0));
    line("loop-thread-end", WaitForSingleObject(thread, 1500));

    DeleteFileA("short.wav");
    DeleteFileA("plain");
    DeleteFileA("long.wav");
    DeleteFileA("nodata.wav");
    ExitProcess(0);
}
