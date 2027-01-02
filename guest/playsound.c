/*
 * winmm の PlaySoundA/W と sndPlaySoundA/W の答え・最後のエラー・戻るまでの時間・鳴っている間の扱いを測るゲスト。
 *
 * 音の割り当て (HKCU\AppEvents\Schemes) で答えが変わる呼び出し (別名、SND_NODEFAULT の無い読めない音) は、sake が割り当てを持てないので
 * ここでは呼ばない。割り当てを替えて測った結果は docs/measured/winmm.md。
 *
 * 時間は、待つ呼び出し (SND_ASYNC の無い呼び出し) が音の長さ (0.5 秒) を待ったか (400 ms 以上) だけを書く。待たない呼び出しの時間は、
 * ファイルを読むホストの速さで変わるので書かない。鳴っている間の扱いは、読む時間の無いメモリの上の長い音で測る。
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

/* 見出しだけのファイル。 */
static void save_head(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, wave, 44, &done, NULL);
    CloseHandle(file);
}

static void save(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, wave, sizeof wave, &done, NULL);
    CloseHandle(file);
}

static DWORD started;
/* 時間を書かない (待たない呼び出し)。 */
static int untimed;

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
    if (!untimed) {
        put(elapsed >= 400 ? " waited" : " at-once");
    }
    put("\r\n");
}

#define TIMED_CASE(label, call, skip)                                                                                  \
    do {                                                                                                               \
        untimed = (skip);                                                                                              \
        begin(label);                                                                                                  \
        report(call);                                                                                                  \
    } while (0)

#define CASE(label, call) TIMED_CASE(label, call, 0)
#define ASYNC_CASE(label, call) TIMED_CASE(label, call, 1)

static void quiet(void) {
    PlaySoundA(NULL, NULL, 0);
}

static void files(const char *label, const char *name, DWORD flags) {
    TIMED_CASE(label, PlaySoundA(name, NULL, flags), (flags & SND_ASYNC) != 0);
    quiet();
}

/* 鳴らしている間と、鳴り終わった後の SND_NOSTOP。 */
static const char *long_sound(void) {
    return (const char *)longer;
}

static void nostop(const char *label) {
    ASYNC_CASE(label, PlaySoundA(long_sound(), NULL, SND_MEMORY | SND_ASYNC | SND_NOSTOP));
}

/* 長い音を鳴らして少し待った後と、`then` の呼び出しの後の SND_NOSTOP。 */
static void playing(const char *label, DWORD flags, const char *then, DWORD then_flags) {
    ASYNC_CASE(label, PlaySoundA(long_sound(), NULL, SND_MEMORY | flags));
    Sleep(500);
    TIMED_CASE("  then", PlaySoundA(then, NULL, then_flags), (then_flags & SND_ASYNC) != 0);
    Sleep(500);
    nostop("  nostop");
    quiet();
    Sleep(500);
}

static DWORD WINAPI looping(void *unused) {
    (void)unused;
    CASE("loop-without-async", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_LOOP));
    return 0;
}

IMPORT LONG WINAPI RegCreateKeyExA(HANDLE key, const char *path, DWORD reserved, char *type, DWORD options, DWORD access, void *security, HANDLE *result, DWORD *disposition);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, const char *path, DWORD options, DWORD access, HANDLE *result);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, const char *name, DWORD *reserved, DWORD *type, BYTE *data, DWORD *size);
IMPORT LONG WINAPI RegSetValueExA(HANDLE key, const char *name, DWORD reserved, DWORD type, const BYTE *data, DWORD size);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
#define HKCU ((HANDLE)(unsigned int)0x80000001u)
static void silent_probe(void) {
    static const char path[] = "AppEvents\\Schemes\\Apps\\.Default\\.Default\\.Current";
    static char old[600];
    HANDLE key = NULL;
    DWORD type = 1, size = sizeof old;
    if (RegOpenKeyExA(HKCU, path, 0, 0xF003Fu, &key) != 0) {
        CASE("probe-no-key", 0);
        return;
    }
    RegQueryValueExA(key, NULL, NULL, &type, (BYTE *)old, &size);
    RegSetValueExA(key, NULL, 0, 1, (const BYTE *)"", 1);
    CASE("probe-silent-missing", PlaySoundA("none.wav", NULL, SND_FILENAME));
    playing("probe-silent-sync", SND_ASYNC, "none.wav", SND_FILENAME);
    playing("probe-silent-async", SND_ASYNC, "none.wav", SND_FILENAME | SND_ASYNC);
    RegSetValueExA(key, NULL, 0, type, (const BYTE *)old, size);
    RegCloseKey(key);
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
    save("short.wav");
    save("plain");
    wave[36] = '.';
    save_head("nodata.wav");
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
    files("noflag-missing-nodefault", "none.wav", SND_NODEFAULT);
    files("nodata-nodefault", "nodata.wav", SND_FILENAME | SND_NODEFAULT);
    files("empty-name", "", SND_NODEFAULT);
    files("alias-unknown-nodefault", "NoSuchAlias", SND_ALIAS | SND_NODEFAULT);
    files("alias-id-unknown", (const char *)0x5A5Au, SND_ALIAS_ID | SND_ASYNC | SND_NODEFAULT);
    files("application", "short.wav", SND_APPLICATION | SND_ASYNC | SND_NODEFAULT);
    files("unknown-flag", "short.wav", SND_FILENAME | SND_ASYNC | 0x80000000u);
    files("nowait", "short.wav", SND_FILENAME | SND_ASYNC | SND_NOWAIT);

    CASE("memory-sync", PlaySoundA((const char *)wave, NULL, SND_MEMORY));
    ASYNC_CASE("memory-async", PlaySoundA((const char *)wave, NULL, SND_MEMORY | SND_ASYNC));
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

    playing("async-nostop", SND_ASYNC, long_sound(), SND_MEMORY | SND_ASYNC | SND_NOSTOP);
    playing("async-nostop-missing", SND_ASYNC, "none.wav", SND_FILENAME | SND_ASYNC | SND_NOSTOP | SND_NODEFAULT);
    playing("async-missing-nodefault", SND_ASYNC, "none.wav", SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
    playing("async-missing-nodefault-sync", SND_ASYNC, "none.wav", SND_FILENAME | SND_NODEFAULT);
    playing("missing-while-playing-noflag", SND_ASYNC, "none.wav", SND_NODEFAULT);
    playing("missing-while-playing-directory", SND_ASYNC, "nodir\\none.wav", SND_FILENAME | SND_NODEFAULT);
    CASE("missing-after-stop", PlaySoundA("none.wav", NULL, SND_FILENAME | SND_NODEFAULT));
    ASYNC_CASE("short-async", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC));
    Sleep(2000);
    CASE("missing-after-end", PlaySoundA("none.wav", NULL, SND_FILENAME | SND_NODEFAULT));
    silent_probe();
    playing("async-nodata", SND_ASYNC, "nodata.wav", SND_FILENAME | SND_NODEFAULT);
    playing("async-unknown-flag", SND_ASYNC, long_sound(), SND_MEMORY | 0x80000000u);
    playing("async-empty", SND_ASYNC, "", SND_NODEFAULT);
    playing("async-short-sync", SND_ASYNC, "short.wav", SND_FILENAME);
    playing("loop", SND_ASYNC | SND_LOOP, long_sound(), SND_MEMORY | SND_ASYNC | SND_NOSTOP);

    CASE("sync-long", PlaySoundA(long_sound(), NULL, SND_MEMORY));
    nostop("  nostop-after-sync");
    quiet();
    Sleep(500);
    ASYNC_CASE("long-async", PlaySoundA(long_sound(), NULL, SND_MEMORY | SND_ASYNC));
    Sleep(6000);
    nostop("  nostop-after-end");
    quiet();

    thread = CreateThread(NULL, 0, looping, NULL, 0, &id);
    line("loop-thread-wait", WaitForSingleObject(thread, 60000));
    CASE("loop-thread-stop", PlaySoundA(NULL, NULL, 0));
    line("loop-thread-end", WaitForSingleObject(thread, 60000));

    DeleteFileA("short.wav");
    DeleteFileA("plain");
    DeleteFileA("nodata.wav");
    ExitProcess(42);
}
