/*
 * winmm の PlaySoundA/W と sndPlaySoundA/W の答え・最後のエラー・戻るまでの時間・鳴っている間の扱いを測るゲスト。
 *
 * 時間は、音の長さ (0.5 秒) を待ったか (400 ms 以上) だけを書く。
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

static BYTE wave[44 + FRAMES];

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
    put(" error=");
    put_hex(error);
    put(elapsed >= 400 ? " waited\r\n" : " at-once\r\n");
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
static void playing(const char *label, DWORD flags) {
    CASE(label, PlaySoundA("short.wav", NULL, flags));
    CASE("  nostop-while", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP));
    CASE("  nostop-missing-while", PlaySoundA("none.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP | SND_NODEFAULT));
    Sleep(3000);
    CASE("  nostop-after", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP));
    quiet();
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

    playing("async-file", SND_FILENAME | SND_ASYNC);
    playing("loop", SND_FILENAME | SND_ASYNC | SND_LOOP);

    CASE("replace-first", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC));
    CASE("replace-second-sync", PlaySoundA("short.wav", NULL, SND_FILENAME));
    CASE("replace-missing-first", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC));
    CASE("replace-missing-second", PlaySoundA("none.wav", NULL, SND_FILENAME | SND_NODEFAULT | SND_ASYNC));
    CASE("  nostop-after-missing", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP));
    quiet();
    CASE("  nostop-after-stop", PlaySoundA("short.wav", NULL, SND_FILENAME | SND_ASYNC | SND_NOSTOP));
    quiet();

    thread = CreateThread(NULL, 0, looping, NULL, 0, &id);
    line("loop-thread-wait", WaitForSingleObject(thread, 1500));
    CASE("loop-thread-stop", PlaySoundA(NULL, NULL, 0));
    line("loop-thread-end", WaitForSingleObject(thread, 1500));

    DeleteFileA("short.wav");
    DeleteFileA("plain");
    DeleteFileA("nodata.wav");
    ExitProcess(0);
}
