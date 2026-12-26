/*
 * 触れない番地を渡した kernel32 の日付と時刻の書式・道筋と名前の探し方・プロセスとスレッドの値・地域と時差・他のプロセスのメモリの
 * 関数の縦断シナリオ (アトムと advapi32 は guest/rawptr.c)。
 *
 * 例外になるか (その番地と、読みか書きか)、エラーを返すか、別の出力 (ROOM) へ先に書くかを、関数の番地の引数ごとに書く。
 */
#include "sehseen.h"

#define MARK 1234u
#define BAD 0x1000u
#define UNSET 0xCDCDCDCDu

typedef DWORD(WINAPI *One)(DWORD);
typedef DWORD(WINAPI *Two)(DWORD, DWORD);
typedef DWORD(WINAPI *Three)(DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Four)(DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Five)(DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Six)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Seven)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

IMPORT DWORD WINAPI GetDateFormatA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetTimeFormatA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetLongPathNameA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetShortPathNameA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SearchPathA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI NeedCurrentDirectoryForExePathA(DWORD);
IMPORT DWORD WINAPI GetDateFormatW(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetTimeFormatW(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetLongPathNameW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetShortPathNameW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SearchPathW(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI NeedCurrentDirectoryForExePathW(DWORD);
IMPORT DWORD WINAPI GetTempFileNameW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetProcessPriorityBoost(DWORD, DWORD);
IMPORT DWORD WINAPI GetProcessTimes(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetThreadPriorityBoost(DWORD, DWORD);
IMPORT DWORD WINAPI GetThreadTimes(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetSystemTimes(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SetThreadErrorMode(DWORD, DWORD);
IMPORT DWORD WINAPI SetThreadStackGuarantee(DWORD);
IMPORT DWORD WINAPI GetCurrentThreadStackLimits(DWORD, DWORD);
IMPORT DWORD WINAPI LCIDToLocaleName(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI LocaleNameToLCID(DWORD, DWORD);
IMPORT DWORD WINAPI GetSystemDefaultLocaleName(DWORD, DWORD);
IMPORT DWORD WINAPI CompareStringOrdinal(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CheckNameLegalDOS8Dot3A(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI CheckNameLegalDOS8Dot3W(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetTimeZoneInformationForYear(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI SystemTimeToTzSpecificLocalTime(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI TzSpecificLocalTimeToSystemTime(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetDynamicTimeZoneInformation(DWORD);
IMPORT DWORD WINAPI GetSystemTimePreciseAsFileTime(DWORD);
IMPORT DWORD WINAPI ReadProcessMemory(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI WriteProcessMemory(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI VirtualQueryEx(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI VirtualProtectEx(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT BOOL WINAPI VirtualProtect(LPVOID, DWORD, DWORD, DWORD *);
IMPORT DWORD WINAPI EnumResourceNamesA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EnumResourceNamesW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EnumResourceLanguagesA(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EnumResourceLanguagesW(DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI FindResourceExA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI FindResourceExW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EnumResourceTypesA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI FindResourceA(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI FindResourceW(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI BeginUpdateResourceA(DWORD, DWORD);
IMPORT DWORD WINAPI BeginUpdateResourceW(DWORD, DWORD);
IMPORT DWORD WINAPI UpdateResourceA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI UpdateResourceW(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI EndUpdateResourceA(DWORD, DWORD);
IMPORT DWORD WINAPI LookupAccountSidA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI LookupAccountNameA(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI LookupPrivilegeNameA(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI GetUserNameW(DWORD, DWORD);
IMPORT DWORD WINAPI SetEntriesInAclW(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI OpenProcessToken(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI OpenThreadToken(DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI ImpersonateSelf(DWORD);
IMPORT DWORD WINAPI DuplicateToken(DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI DuplicateTokenEx(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
IMPORT DWORD WINAPI MapGenericMask(DWORD, DWORD);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signaled, LPCSTR name);

/* 一つの呼び出し。引数の MOMENT から後は下の表の番地に読み替える。shown が偽なら値は 0 でないかだけを書く。 */
typedef struct {
    const char *name;
    const void *function;
    DWORD count;
    BOOL shown;
    DWORD arguments[7];
} Case;

#define PLACE 0xF0000000u
#define MOMENT (PLACE + 0)
#define ROOM (PLACE + 1)
#define SIZE (PLACE + 2)
#define TEXT (PLACE + 3)
#define WTEXT (PLACE + 4)
#define TEXTDOT (PLACE + 5)
#define WTEXTDOT (PLACE + 6)
#define TEXTWINDOWS (PLACE + 7)
#define WTEXTWINDOWS (PLACE + 8)
#define TEXTSYSTEM (PLACE + 9)
#define WTEXTSYSTEM (PLACE + 10)
#define OPENED (PLACE + 11)
/* 利用者のプログラムの触れない番地。 */
#define KERNEL (PLACE + 12)
/* 呼ぶたびに見張り (PAGE_GUARD) を付け直すページ。 */
#define GUARDED (PLACE + 13)
#define SYSTEMSID (PLACE + 14)
#define TEXTSYSTEMNAME (PLACE + 15)
#define PRIVILEGELUID (PLACE + 16)
/* 行のたびに 100 に戻す大きさ。 */
#define LARGE (PLACE + 17)
#define LARGE2 (PLACE + 18)
/* SetEntriesInAcl の項目 (EXPLICIT_ACCESS)。正しいもの、持ち主が NULL と触れない番地の SID・名前・型付き。 */
#define ENTRY (PLACE + 19)
#define ENTRYSIDNULL (PLACE + 20)
#define ENTRYSIDBAD (PLACE + 21)
#define ENTRYNAMENULL (PLACE + 22)
#define ENTRYNAMEBAD (PLACE + 23)
#define ENTRYOBJECTSBAD (PLACE + 24)
/* 自分のプロセスのトークン (TOKEN_QUERY | TOKEN_DUPLICATE)。 */
#define TOKEN (PLACE + 25)

static unsigned short moment[8] = {2026, 1, 1, 5, 13, 45, 59, 7};
static DWORD room[64];
static DWORD large;
static DWORD large2;
/* S-1-5-18。 */
static unsigned char system_sid[12] = {1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0};
static DWORD privilege_luid[2] = {23, 0};
static DWORD size;
/* 権利・仕方・継承・MultipleTrustee・操作・持ち主の形・種類・持ち主。 */
static DWORD entries[6][8] = {
    {1, 1, 0, 0, 0, 0, 0, 0}, {1, 1, 0, 0, 0, 0, 0, 0},          {1, 1, 0, 0, 0, 0, 0, 0xFFFF0000u},
    {1, 1, 0, 0, 0, 1, 0, 0}, {1, 1, 0, 0, 0, 1, 0, 0xFFFF0000u}, {1, 1, 0, 0, 0, 3, 0, 0xFFFF0000u},
};
static DWORD *PLACES[] = {
    (DWORD *)moment, room, &size, (DWORD *)"dhx", (DWORD *)L"dhx", (DWORD *)".", (DWORD *)L".", (DWORD *)"C:\\Windows", (DWORD *)L"C:\\Windows", (DWORD *)"system32", (DWORD *)L"system32", NULL, (DWORD *)0xFFFF0000u, NULL, (DWORD *)system_sid, (DWORD *)"SYSTEM", privilege_luid, &large, &large2, entries[0], entries[1], entries[2], entries[3], entries[4], entries[5], NULL,
};

static const Case CASES[] = {
    {"GetDateFormatA.moment", GetDateFormatA, 6, TRUE, {0x409, 0, BAD, TEXT, ROOM, 60}},
    {"GetDateFormatA.format", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, KERNEL, ROOM, 60}},
    {"GetDateFormatA.out", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 60}},
    {"GetDateFormatA.out.small", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 1}},
    {"GetDateFormatA.out.zero", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 0}},
    {"GetDateFormatA.moment_and_format", GetDateFormatA, 6, TRUE, {0x409, 0, BAD, 0x2000, ROOM, 60}},
    {"GetDateFormatA.format_and_out", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, 0x2000, BAD, 60}},
    {"GetDateFormatA.moment.bad_flags", GetDateFormatA, 6, TRUE, {0x409, 0x33, BAD, 0, ROOM, 60}},
    {"GetDateFormatA.moment.bad_locale", GetDateFormatA, 6, TRUE, {0xFFFF, 0, BAD, TEXT, ROOM, 60}},
    {"GetDateFormatA.format.bad_locale", GetDateFormatA, 6, TRUE, {0xFFFF, 0, MOMENT, BAD, ROOM, 60}},
    {"GetDateFormatA.moment.negative", GetDateFormatA, 6, TRUE, {0x409, 0, BAD, TEXT, ROOM, 0xFFFFFFFFu}},
    {"GetDateFormatA.format.guard", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, GUARDED, ROOM, 60}},
    {"GetDateFormatA.out.guard", GetDateFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, GUARDED, 60}},
    {"GetTimeFormatA.moment", GetTimeFormatA, 6, TRUE, {0x409, 0, BAD, TEXT, ROOM, 60}},
    {"GetTimeFormatA.format", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, KERNEL, ROOM, 60}},
    {"GetTimeFormatA.out", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 60}},
    {"GetTimeFormatA.out.small", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 1}},
    {"GetTimeFormatA.out.zero", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, BAD, 0}},
    {"GetTimeFormatA.moment_and_format", GetTimeFormatA, 6, TRUE, {0x409, 0, BAD, 0x2000, ROOM, 60}},
    {"GetTimeFormatA.format_and_out", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, 0x2000, BAD, 60}},
    {"GetTimeFormatA.moment.bad_flags", GetTimeFormatA, 6, TRUE, {0x409, 0x33, BAD, 0, ROOM, 60}},
    {"GetTimeFormatA.moment.bad_locale", GetTimeFormatA, 6, TRUE, {0xFFFF, 0, BAD, TEXT, ROOM, 60}},
    {"GetTimeFormatA.format.bad_locale", GetTimeFormatA, 6, TRUE, {0xFFFF, 0, MOMENT, BAD, ROOM, 60}},
    {"GetTimeFormatA.moment.negative", GetTimeFormatA, 6, TRUE, {0x409, 0, BAD, TEXT, ROOM, 0xFFFFFFFFu}},
    {"GetTimeFormatA.format.guard", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, GUARDED, ROOM, 60}},
    {"GetTimeFormatA.out.guard", GetTimeFormatA, 6, TRUE, {0x409, 0, MOMENT, TEXT, GUARDED, 60}},
    {"GetLongPathNameA.name", GetLongPathNameA, 3, TRUE, {BAD, ROOM, 60}},
    {"GetLongPathNameA.out", GetLongPathNameA, 3, TRUE, {TEXTDOT, BAD, 60}},
    {"GetLongPathNameA.out.small", GetLongPathNameA, 3, TRUE, {TEXTDOT, BAD, 1}},
    {"GetLongPathNameA.both", GetLongPathNameA, 3, TRUE, {BAD, 0x2000, 60}},
    {"GetLongPathNameA.name.guard", GetLongPathNameA, 3, TRUE, {GUARDED, ROOM, 60}},
    {"GetLongPathNameA.out.guard", GetLongPathNameA, 3, TRUE, {TEXTDOT, GUARDED, 60}},
    {"GetShortPathNameA.name", GetShortPathNameA, 3, TRUE, {BAD, ROOM, 60}},
    {"GetShortPathNameA.out", GetShortPathNameA, 3, TRUE, {TEXTDOT, BAD, 60}},
    {"GetShortPathNameA.out.small", GetShortPathNameA, 3, TRUE, {TEXTDOT, BAD, 1}},
    {"GetShortPathNameA.both", GetShortPathNameA, 3, TRUE, {BAD, 0x2000, 60}},
    {"GetShortPathNameA.name.guard", GetShortPathNameA, 3, TRUE, {GUARDED, ROOM, 60}},
    {"GetShortPathNameA.out.guard", GetShortPathNameA, 3, TRUE, {TEXTDOT, GUARDED, 60}},
    {"SearchPathA.places", SearchPathA, 6, TRUE, {BAD, TEXT, 0, 60, ROOM, 0}},
    {"SearchPathA.name", SearchPathA, 6, TRUE, {0, BAD, 0, 60, ROOM, 0}},
    {"SearchPathA.extension", SearchPathA, 6, FALSE, {TEXTWINDOWS, TEXTSYSTEM, BAD, 60, ROOM, 0}},
    {"SearchPathA.out", SearchPathA, 6, FALSE, {TEXTWINDOWS, TEXTSYSTEM, 0, 60, BAD, 0}},
    {"SearchPathA.part", SearchPathA, 6, FALSE, {TEXTWINDOWS, TEXTSYSTEM, 0, 60, ROOM, BAD}},
    {"SearchPathA.part.missing", SearchPathA, 6, FALSE, {TEXTWINDOWS, TEXT, 0, 60, ROOM, BAD}},
    {"SearchPathA.places_and_name", SearchPathA, 6, TRUE, {BAD, 0x2000, 0x3000, 60, ROOM, 0}},
    {"SearchPathA.extension.missing", SearchPathA, 6, TRUE, {TEXTWINDOWS, TEXT, BAD, 60, ROOM, 0}},
    {"NeedCurrentDirectoryForExePathA.name", NeedCurrentDirectoryForExePathA, 1, TRUE, {BAD}},
    {"GetDateFormatW.moment", GetDateFormatW, 6, TRUE, {0x409, 0, BAD, WTEXT, ROOM, 60}},
    {"GetDateFormatW.format", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, KERNEL, ROOM, 60}},
    {"GetDateFormatW.out", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 60}},
    {"GetDateFormatW.out.small", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 1}},
    {"GetDateFormatW.out.zero", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 0}},
    {"GetDateFormatW.moment_and_format", GetDateFormatW, 6, TRUE, {0x409, 0, BAD, 0x2000, ROOM, 60}},
    {"GetDateFormatW.format_and_out", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, 0x2000, BAD, 60}},
    {"GetDateFormatW.moment.bad_flags", GetDateFormatW, 6, TRUE, {0x409, 0x33, BAD, 0, ROOM, 60}},
    {"GetDateFormatW.moment.bad_locale", GetDateFormatW, 6, TRUE, {0xFFFF, 0, BAD, WTEXT, ROOM, 60}},
    {"GetDateFormatW.format.bad_locale", GetDateFormatW, 6, TRUE, {0xFFFF, 0, MOMENT, BAD, ROOM, 60}},
    {"GetDateFormatW.moment.negative", GetDateFormatW, 6, TRUE, {0x409, 0, BAD, WTEXT, ROOM, 0xFFFFFFFFu}},
    {"GetDateFormatW.format.guard", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, GUARDED, ROOM, 60}},
    {"GetDateFormatW.out.guard", GetDateFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, GUARDED, 60}},
    {"GetTimeFormatW.moment", GetTimeFormatW, 6, TRUE, {0x409, 0, BAD, WTEXT, ROOM, 60}},
    {"GetTimeFormatW.format", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, KERNEL, ROOM, 60}},
    {"GetTimeFormatW.out", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 60}},
    {"GetTimeFormatW.out.small", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 1}},
    {"GetTimeFormatW.out.zero", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, BAD, 0}},
    {"GetTimeFormatW.moment_and_format", GetTimeFormatW, 6, TRUE, {0x409, 0, BAD, 0x2000, ROOM, 60}},
    {"GetTimeFormatW.format_and_out", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, 0x2000, BAD, 60}},
    {"GetTimeFormatW.moment.bad_flags", GetTimeFormatW, 6, TRUE, {0x409, 0x33, BAD, 0, ROOM, 60}},
    {"GetTimeFormatW.moment.bad_locale", GetTimeFormatW, 6, TRUE, {0xFFFF, 0, BAD, WTEXT, ROOM, 60}},
    {"GetTimeFormatW.format.bad_locale", GetTimeFormatW, 6, TRUE, {0xFFFF, 0, MOMENT, BAD, ROOM, 60}},
    {"GetTimeFormatW.moment.negative", GetTimeFormatW, 6, TRUE, {0x409, 0, BAD, WTEXT, ROOM, 0xFFFFFFFFu}},
    {"GetTimeFormatW.format.guard", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, GUARDED, ROOM, 60}},
    {"GetTimeFormatW.out.guard", GetTimeFormatW, 6, TRUE, {0x409, 0, MOMENT, WTEXT, GUARDED, 60}},
    {"GetLongPathNameW.name", GetLongPathNameW, 3, TRUE, {BAD, ROOM, 60}},
    {"GetLongPathNameW.out", GetLongPathNameW, 3, TRUE, {WTEXTDOT, BAD, 60}},
    {"GetLongPathNameW.out.small", GetLongPathNameW, 3, TRUE, {WTEXTDOT, BAD, 1}},
    {"GetLongPathNameW.both", GetLongPathNameW, 3, TRUE, {BAD, 0x2000, 60}},
    {"GetLongPathNameW.name.guard", GetLongPathNameW, 3, TRUE, {GUARDED, ROOM, 60}},
    {"GetLongPathNameW.out.guard", GetLongPathNameW, 3, TRUE, {WTEXTDOT, GUARDED, 60}},
    {"GetShortPathNameW.name", GetShortPathNameW, 3, TRUE, {BAD, ROOM, 60}},
    {"GetShortPathNameW.out", GetShortPathNameW, 3, TRUE, {WTEXTDOT, BAD, 60}},
    {"GetShortPathNameW.out.small", GetShortPathNameW, 3, TRUE, {WTEXTDOT, BAD, 1}},
    {"GetShortPathNameW.both", GetShortPathNameW, 3, TRUE, {BAD, 0x2000, 60}},
    {"GetShortPathNameW.name.guard", GetShortPathNameW, 3, TRUE, {GUARDED, ROOM, 60}},
    {"GetShortPathNameW.out.guard", GetShortPathNameW, 3, TRUE, {WTEXTDOT, GUARDED, 60}},
    {"SearchPathW.places", SearchPathW, 6, TRUE, {BAD, WTEXT, 0, 60, ROOM, 0}},
    {"SearchPathW.name", SearchPathW, 6, TRUE, {0, BAD, 0, 60, ROOM, 0}},
    {"SearchPathW.extension", SearchPathW, 6, FALSE, {WTEXTWINDOWS, WTEXTSYSTEM, BAD, 60, ROOM, 0}},
    {"SearchPathW.out", SearchPathW, 6, FALSE, {WTEXTWINDOWS, WTEXTSYSTEM, 0, 60, BAD, 0}},
    {"SearchPathW.part", SearchPathW, 6, FALSE, {WTEXTWINDOWS, WTEXTSYSTEM, 0, 60, ROOM, BAD}},
    {"SearchPathW.part.missing", SearchPathW, 6, FALSE, {WTEXTWINDOWS, WTEXT, 0, 60, ROOM, BAD}},
    {"SearchPathW.places_and_name", SearchPathW, 6, TRUE, {BAD, 0x2000, 0x3000, 60, ROOM, 0}},
    {"SearchPathW.extension.missing", SearchPathW, 6, TRUE, {WTEXTWINDOWS, WTEXT, BAD, 60, ROOM, 0}},
    {"NeedCurrentDirectoryForExePathW.name", NeedCurrentDirectoryForExePathW, 1, TRUE, {BAD}},
    {"GetTempFileNameW.directory", GetTempFileNameW, 4, TRUE, {BAD, WTEXT, 1, ROOM}},
    {"GetTempFileNameW.prefix", GetTempFileNameW, 4, TRUE, {WTEXTDOT, BAD, 1, ROOM}},
    {"GetTempFileNameW.out", GetTempFileNameW, 4, TRUE, {WTEXTDOT, WTEXT, 1, BAD}},
    {"GetTempFileNameW.directory_and_prefix", GetTempFileNameW, 4, TRUE, {BAD, 0x2000, 1, ROOM}},
    {"GetTempFileNameW.out.guard", GetTempFileNameW, 4, TRUE, {WTEXTDOT, WTEXT, 1, GUARDED}},
    {"GetProcessPriorityBoost.out", GetProcessPriorityBoost, 2, TRUE, {0xFFFFFFFFu, BAD}},
    {"GetProcessPriorityBoost.out.bad_handle", GetProcessPriorityBoost, 2, TRUE, {0, BAD}},
    {"GetProcessPriorityBoost.out.guard", GetProcessPriorityBoost, 2, TRUE, {0xFFFFFFFFu, GUARDED}},
    {"GetProcessTimes.created", GetProcessTimes, 5, TRUE, {0xFFFFFFFFu, BAD, ROOM, ROOM, ROOM}},
    {"GetProcessTimes.exited", GetProcessTimes, 5, TRUE, {0xFFFFFFFFu, ROOM, BAD, ROOM, ROOM}},
    {"GetProcessTimes.kernel", GetProcessTimes, 5, TRUE, {0xFFFFFFFFu, ROOM, ROOM, BAD, ROOM}},
    {"GetProcessTimes.user", GetProcessTimes, 5, TRUE, {0xFFFFFFFFu, ROOM, ROOM, ROOM, BAD}},
    {"GetProcessTimes.all", GetProcessTimes, 5, TRUE, {0xFFFFFFFFu, BAD, 0x2000, 0x3000, 0x4000}},
    {"GetProcessTimes.all.bad_handle", GetProcessTimes, 5, TRUE, {0, BAD, 0x2000, 0x3000, 0x4000}},
    {"GetThreadPriorityBoost.out", GetThreadPriorityBoost, 2, TRUE, {0xFFFFFFFEu, BAD}},
    {"GetThreadPriorityBoost.out.bad_handle", GetThreadPriorityBoost, 2, TRUE, {0, BAD}},
    {"GetThreadPriorityBoost.out.guard", GetThreadPriorityBoost, 2, TRUE, {0xFFFFFFFEu, GUARDED}},
    {"GetThreadTimes.created", GetThreadTimes, 5, TRUE, {0xFFFFFFFEu, BAD, ROOM, ROOM, ROOM}},
    {"GetThreadTimes.exited", GetThreadTimes, 5, TRUE, {0xFFFFFFFEu, ROOM, BAD, ROOM, ROOM}},
    {"GetThreadTimes.kernel", GetThreadTimes, 5, TRUE, {0xFFFFFFFEu, ROOM, ROOM, BAD, ROOM}},
    {"GetThreadTimes.user", GetThreadTimes, 5, TRUE, {0xFFFFFFFEu, ROOM, ROOM, ROOM, BAD}},
    {"GetThreadTimes.all", GetThreadTimes, 5, TRUE, {0xFFFFFFFEu, BAD, 0x2000, 0x3000, 0x4000}},
    {"GetThreadTimes.all.bad_handle", GetThreadTimes, 5, TRUE, {0, BAD, 0x2000, 0x3000, 0x4000}},
    {"GetSystemTimes.idle", GetSystemTimes, 3, TRUE, {BAD, ROOM, ROOM}},
    {"GetSystemTimes.kernel", GetSystemTimes, 3, TRUE, {ROOM, BAD, ROOM}},
    {"GetSystemTimes.user", GetSystemTimes, 3, TRUE, {ROOM, ROOM, BAD}},
    {"GetSystemTimes.all", GetSystemTimes, 3, TRUE, {BAD, 0x2000, 0x3000}},
    {"SetThreadErrorMode.old", SetThreadErrorMode, 2, TRUE, {1, BAD}},
    {"SetThreadErrorMode.old.bad_mode", SetThreadErrorMode, 2, TRUE, {4, BAD}},
    {"SetThreadErrorMode.old.guard", SetThreadErrorMode, 2, TRUE, {1, GUARDED}},
    {"SetThreadStackGuarantee.bytes", SetThreadStackGuarantee, 1, TRUE, {BAD}},
    {"GetCurrentThreadStackLimits.low", GetCurrentThreadStackLimits, 2, FALSE, {BAD, ROOM}},
    {"GetCurrentThreadStackLimits.high", GetCurrentThreadStackLimits, 2, FALSE, {ROOM, BAD}},
    {"GetCurrentThreadStackLimits.both", GetCurrentThreadStackLimits, 2, FALSE, {BAD, 0x2000}},
    {"LCIDToLocaleName.out", LCIDToLocaleName, 4, TRUE, {0x409, BAD, 20, 0}},
    {"LCIDToLocaleName.out.small", LCIDToLocaleName, 4, TRUE, {0x409, BAD, 2, 0}},
    {"LocaleNameToLCID.name", LocaleNameToLCID, 2, TRUE, {BAD, 0}},
    {"GetSystemDefaultLocaleName.out", GetSystemDefaultLocaleName, 2, TRUE, {BAD, 20}},
    {"CompareStringOrdinal.one", CompareStringOrdinal, 5, TRUE, {BAD, 2, WTEXT, 2, 0}},
    {"CompareStringOrdinal.two", CompareStringOrdinal, 5, TRUE, {WTEXT, 2, BAD, 2, 0}},
    {"CompareStringOrdinal.one.to_end", CompareStringOrdinal, 5, TRUE, {BAD, 0xFFFFFFFFu, WTEXT, 2, 0}},
    {"CompareStringOrdinal.one.empty", CompareStringOrdinal, 5, TRUE, {BAD, 0, WTEXT, 2, 0}},
    {"CompareStringOrdinal.both", CompareStringOrdinal, 5, TRUE, {BAD, 2, 0x2000, 2, 1}},
    {"CheckNameLegalDOS8Dot3A.name", CheckNameLegalDOS8Dot3A, 5, TRUE, {BAD, 0, 0, 0, ROOM}},
    {"CheckNameLegalDOS8Dot3A.legal", CheckNameLegalDOS8Dot3A, 5, TRUE, {TEXT, 0, 0, 0, BAD}},
    {"CheckNameLegalDOS8Dot3A.spaces", CheckNameLegalDOS8Dot3A, 5, TRUE, {TEXT, 0, 0, BAD, ROOM}},
    {"CheckNameLegalDOS8Dot3A.oem", CheckNameLegalDOS8Dot3A, 5, TRUE, {TEXT, BAD, 13, 0, ROOM}},
    {"CheckNameLegalDOS8Dot3A.oem_and_spaces", CheckNameLegalDOS8Dot3A, 5, TRUE, {TEXT, BAD, 13, 0x2000, ROOM}},
    {"CheckNameLegalDOS8Dot3W.name", CheckNameLegalDOS8Dot3W, 5, TRUE, {BAD, 0, 0, 0, ROOM}},
    {"CheckNameLegalDOS8Dot3W.legal", CheckNameLegalDOS8Dot3W, 5, TRUE, {WTEXT, 0, 0, 0, BAD}},
    {"CheckNameLegalDOS8Dot3W.spaces", CheckNameLegalDOS8Dot3W, 5, TRUE, {WTEXT, 0, 0, BAD, ROOM}},
    {"CheckNameLegalDOS8Dot3W.oem", CheckNameLegalDOS8Dot3W, 5, TRUE, {WTEXT, BAD, 13, 0, ROOM}},
    {"GetTimeZoneInformationForYear.zone", GetTimeZoneInformationForYear, 3, TRUE, {2020, BAD, ROOM}},
    {"GetTimeZoneInformationForYear.out", GetTimeZoneInformationForYear, 3, TRUE, {2020, 0, BAD}},
    {"SystemTimeToTzSpecificLocalTime.zone", SystemTimeToTzSpecificLocalTime, 3, TRUE, {BAD, MOMENT, ROOM}},
    {"SystemTimeToTzSpecificLocalTime.from", SystemTimeToTzSpecificLocalTime, 3, TRUE, {0, BAD, ROOM}},
    {"SystemTimeToTzSpecificLocalTime.to", SystemTimeToTzSpecificLocalTime, 3, TRUE, {0, MOMENT, BAD}},
    {"SystemTimeToTzSpecificLocalTime.zone_and_from", SystemTimeToTzSpecificLocalTime, 3, TRUE, {BAD, 0x2000, ROOM}},
    {"TzSpecificLocalTimeToSystemTime.zone", TzSpecificLocalTimeToSystemTime, 3, TRUE, {BAD, MOMENT, ROOM}},
    {"TzSpecificLocalTimeToSystemTime.from", TzSpecificLocalTimeToSystemTime, 3, TRUE, {0, BAD, ROOM}},
    {"TzSpecificLocalTimeToSystemTime.to", TzSpecificLocalTimeToSystemTime, 3, TRUE, {0, MOMENT, BAD}},
    {"TzSpecificLocalTimeToSystemTime.zone_and_from", TzSpecificLocalTimeToSystemTime, 3, TRUE, {BAD, 0x2000, ROOM}},
    {"GetDynamicTimeZoneInformation.out", GetDynamicTimeZoneInformation, 1, TRUE, {BAD}},
    {"GetSystemTimePreciseAsFileTime.out", GetSystemTimePreciseAsFileTime, 1, TRUE, {BAD}},
    {"ReadProcessMemory.from", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, BAD, ROOM, 4, SIZE}},
    {"ReadProcessMemory.to", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, MOMENT, BAD, 4, SIZE}},
    {"ReadProcessMemory.count", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, MOMENT, ROOM, 4, BAD}},
    {"ReadProcessMemory.both", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, BAD, 0x2000, 4, 0}},
    {"ReadProcessMemory.from.guard", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, GUARDED, ROOM, 4, SIZE}},
    {"ReadProcessMemory.kernel", ReadProcessMemory, 5, TRUE, {0xFFFFFFFFu, KERNEL, ROOM, 4, SIZE}},
    {"WriteProcessMemory.to", WriteProcessMemory, 5, TRUE, {0xFFFFFFFFu, BAD, MOMENT, 4, SIZE}},
    {"WriteProcessMemory.from", WriteProcessMemory, 5, TRUE, {0xFFFFFFFFu, ROOM, BAD, 4, SIZE}},
    {"WriteProcessMemory.count", WriteProcessMemory, 5, TRUE, {0xFFFFFFFFu, ROOM, MOMENT, 4, BAD}},
    {"WriteProcessMemory.to.guard", WriteProcessMemory, 5, TRUE, {0xFFFFFFFFu, GUARDED, MOMENT, 4, SIZE}},
    {"WriteProcessMemory.kernel", WriteProcessMemory, 5, TRUE, {0xFFFFFFFFu, KERNEL, MOMENT, 4, SIZE}},
    {"GetSystemDefaultLocaleName.null.four", GetSystemDefaultLocaleName, 2, TRUE, {0, 4}},
    {"GetSystemDefaultLocaleName.null.five", GetSystemDefaultLocaleName, 2, TRUE, {0, 5}},
    {"GetSystemDefaultLocaleName.null.six", GetSystemDefaultLocaleName, 2, TRUE, {0, 6}},
    {"GetSystemDefaultLocaleName.null.negative", GetSystemDefaultLocaleName, 2, TRUE, {0, 0xFFFFFFFFu}},
    {"GetSystemDefaultLocaleName.out.five", GetSystemDefaultLocaleName, 2, TRUE, {BAD, 5}},
    {"VirtualQueryEx.out", VirtualQueryEx, 4, TRUE, {0xFFFFFFFFu, MOMENT, BAD, 28}},
    {"VirtualProtectEx.old", VirtualProtectEx, 5, TRUE, {0xFFFFFFFFu, GUARDED, 4096, 4, BAD}},
    {"EnumResourceNamesA.type", EnumResourceNamesA, 4, TRUE, {0, BAD, 0, 0}},
    {"EnumResourceNamesA.type.guard", EnumResourceNamesA, 4, TRUE, {0, GUARDED, 0, 0}},
    {"EnumResourceNamesW.type", EnumResourceNamesW, 4, TRUE, {0, BAD, 0, 0}},
    {"EnumResourceNamesW.type.guard", EnumResourceNamesW, 4, TRUE, {0, GUARDED, 0, 0}},
    {"EnumResourceLanguagesA.type", EnumResourceLanguagesA, 5, TRUE, {0, BAD, TEXT, 0, 0}},
    {"EnumResourceLanguagesA.name", EnumResourceLanguagesA, 5, TRUE, {0, TEXT, BAD, 0, 0}},
    {"EnumResourceLanguagesA.both", EnumResourceLanguagesA, 5, TRUE, {0, BAD, 0x2000, 0, 0}},
    {"EnumResourceLanguagesW.type", EnumResourceLanguagesW, 5, TRUE, {0, BAD, WTEXT, 0, 0}},
    {"EnumResourceLanguagesW.name", EnumResourceLanguagesW, 5, TRUE, {0, WTEXT, BAD, 0, 0}},
    {"EnumResourceLanguagesW.both", EnumResourceLanguagesW, 5, TRUE, {0, BAD, 0x2000, 0, 0}},
    {"FindResourceExA.type", FindResourceExA, 4, TRUE, {0, BAD, TEXT, 0}},
    {"FindResourceExA.name", FindResourceExA, 4, TRUE, {0, TEXT, BAD, 0}},
    {"FindResourceExA.both", FindResourceExA, 4, TRUE, {0, BAD, 0x2000, 0}},
    {"FindResourceExW.type", FindResourceExW, 4, TRUE, {0, BAD, WTEXT, 0}},
    {"FindResourceExW.name", FindResourceExW, 4, TRUE, {0, WTEXT, BAD, 0}},
    {"FindResourceExW.both", FindResourceExW, 4, TRUE, {0, BAD, 0x2000, 0}},
    {"EnumResourceTypesA.noresources", EnumResourceTypesA, 3, TRUE, {0, 0, 0}},
    {"EnumResourceNamesA.noresources", EnumResourceNamesA, 4, TRUE, {0, TEXT, 0, 0}},
    {"EnumResourceLanguagesA.noresources", EnumResourceLanguagesA, 5, TRUE, {0, TEXT, TEXT, 0, 0}},
    {"FindResourceA.noresources", FindResourceA, 3, TRUE, {0, TEXT, TEXT}},
    {"FindResourceExA.noresources", FindResourceExA, 4, TRUE, {0, TEXT, TEXT, 0}},
    {"FindResourceA.name", FindResourceA, 3, TRUE, {0, BAD, TEXT}},
    {"EnumResourceNamesA.kernel.1", EnumResourceNamesA, 4, TRUE, {0, KERNEL, 0, 0}},
    {"EnumResourceNamesA.guarded.1", EnumResourceNamesA, 4, TRUE, {0, GUARDED, 0, 0}},
    {"EnumResourceNamesW.kernel.1", EnumResourceNamesW, 4, TRUE, {0, KERNEL, 0, 0}},
    {"EnumResourceNamesW.guarded.1", EnumResourceNamesW, 4, TRUE, {0, GUARDED, 0, 0}},
    {"EnumResourceLanguagesA.kernel.1", EnumResourceLanguagesA, 5, TRUE, {0, KERNEL, TEXT, 0, 0}},
    {"EnumResourceLanguagesA.guarded.1", EnumResourceLanguagesA, 5, TRUE, {0, GUARDED, TEXT, 0, 0}},
    {"EnumResourceLanguagesA.kernel.2", EnumResourceLanguagesA, 5, TRUE, {0, TEXT, KERNEL, 0, 0}},
    {"EnumResourceLanguagesA.guarded.2", EnumResourceLanguagesA, 5, TRUE, {0, TEXT, GUARDED, 0, 0}},
    {"EnumResourceLanguagesW.kernel.1", EnumResourceLanguagesW, 5, TRUE, {0, KERNEL, WTEXT, 0, 0}},
    {"EnumResourceLanguagesW.guarded.1", EnumResourceLanguagesW, 5, TRUE, {0, GUARDED, WTEXT, 0, 0}},
    {"EnumResourceLanguagesW.kernel.2", EnumResourceLanguagesW, 5, TRUE, {0, WTEXT, KERNEL, 0, 0}},
    {"EnumResourceLanguagesW.guarded.2", EnumResourceLanguagesW, 5, TRUE, {0, WTEXT, GUARDED, 0, 0}},
    {"FindResourceA.kernel.1", FindResourceA, 3, TRUE, {0, KERNEL, TEXT}},
    {"FindResourceA.guarded.1", FindResourceA, 3, TRUE, {0, GUARDED, TEXT}},
    {"FindResourceA.kernel.2", FindResourceA, 3, TRUE, {0, TEXT, KERNEL}},
    {"FindResourceA.guarded.2", FindResourceA, 3, TRUE, {0, TEXT, GUARDED}},
    {"FindResourceW.kernel.1", FindResourceW, 3, TRUE, {0, KERNEL, WTEXT}},
    {"FindResourceW.guarded.1", FindResourceW, 3, TRUE, {0, GUARDED, WTEXT}},
    {"FindResourceW.kernel.2", FindResourceW, 3, TRUE, {0, WTEXT, KERNEL}},
    {"FindResourceW.guarded.2", FindResourceW, 3, TRUE, {0, WTEXT, GUARDED}},
    {"FindResourceExA.kernel.1", FindResourceExA, 4, TRUE, {0, KERNEL, TEXT, 0}},
    {"FindResourceExA.guarded.1", FindResourceExA, 4, TRUE, {0, GUARDED, TEXT, 0}},
    {"FindResourceExA.kernel.2", FindResourceExA, 4, TRUE, {0, TEXT, KERNEL, 0}},
    {"FindResourceExA.guarded.2", FindResourceExA, 4, TRUE, {0, TEXT, GUARDED, 0}},
    {"FindResourceExW.kernel.1", FindResourceExW, 4, TRUE, {0, KERNEL, WTEXT, 0}},
    {"FindResourceExW.guarded.1", FindResourceExW, 4, TRUE, {0, GUARDED, WTEXT, 0}},
    {"FindResourceExW.kernel.2", FindResourceExW, 4, TRUE, {0, WTEXT, KERNEL, 0}},
    {"FindResourceExW.guarded.2", FindResourceExW, 4, TRUE, {0, WTEXT, GUARDED, 0}},
    {"BeginUpdateResourceA.kernel", BeginUpdateResourceA, 2, TRUE, {KERNEL, 0}},
    {"BeginUpdateResourceA.guarded", BeginUpdateResourceA, 2, TRUE, {GUARDED, 0}},
    {"BeginUpdateResourceW.kernel", BeginUpdateResourceW, 2, TRUE, {KERNEL, 0}},
    {"BeginUpdateResourceW.guarded", BeginUpdateResourceW, 2, TRUE, {GUARDED, 0}},
    {"UpdateResourceA.handle", UpdateResourceA, 6, TRUE, {KERNEL, KERNEL, KERNEL, 0, KERNEL, 4}},
    {"UpdateResourceA.handle.type_only", UpdateResourceA, 6, TRUE, {0x1234, KERNEL, 0, 0, 0, 0}},
    {"UpdateResourceA.handle.name_only", UpdateResourceA, 6, TRUE, {0x1234, 0, KERNEL, 0, 0, 0}},
    {"UpdateResourceA.handle.data", UpdateResourceA, 6, TRUE, {0x1234, TEXT, TEXT, 0, KERNEL, 4}},
    {"UpdateResourceW.handle.names", UpdateResourceW, 6, TRUE, {0x1234, KERNEL, KERNEL, 0, 0, 0}},
    {"UpdateResourceW.handle.type_only", UpdateResourceW, 6, TRUE, {0x1234, KERNEL, 0, 0, 0, 0}},
    {"UpdateResourceA.handle.free", UpdateResourceA, 6, TRUE, {BAD, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.free", EndUpdateResourceA, 2, TRUE, {BAD, 1}},
    {"UpdateResourceA.handle.one", UpdateResourceA, 6, TRUE, {0x1001u, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.one", EndUpdateResourceA, 2, TRUE, {0x1001u, 1}},
    {"UpdateResourceA.handle.two", UpdateResourceA, 6, TRUE, {0x1002u, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.two", EndUpdateResourceA, 2, TRUE, {0x1002u, 1}},
    {"UpdateResourceA.handle.four", UpdateResourceA, 6, TRUE, {0x1004u, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.four", EndUpdateResourceA, 2, TRUE, {0x1004u, 1}},
    {"UpdateResourceA.handle.eight", UpdateResourceA, 6, TRUE, {0x1008u, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.eight", EndUpdateResourceA, 2, TRUE, {0x1008u, 1}},
    {"UpdateResourceA.handle.guarded", UpdateResourceA, 6, TRUE, {GUARDED, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.guarded", EndUpdateResourceA, 2, TRUE, {GUARDED, 1}},
    {"UpdateResourceA.handle.kernel", UpdateResourceA, 6, TRUE, {KERNEL, TEXT, TEXT, 0, 0, 0}},
    {"EndUpdateResourceA.handle.kernel", EndUpdateResourceA, 2, TRUE, {KERNEL, 1}},
    {"UpdateResourceA.handle.no_type", UpdateResourceA, 6, TRUE, {BAD, 0, TEXT, 0, 0, 0}},
    {"UpdateResourceA.handle.sizes", UpdateResourceA, 6, TRUE, {BAD, TEXT, TEXT, 0, 0, 4}},
    {"UpdateResourceA.handle.order", UpdateResourceA, 6, TRUE, {BAD, KERNEL, KERNEL, 0, 0, 0}},
    {"UpdateResourceW.handle.order", UpdateResourceW, 6, TRUE, {BAD, KERNEL, KERNEL, 0, 0, 0}},
    {"EndUpdateResourceA.handle.keep", EndUpdateResourceA, 2, TRUE, {BAD, 0}},
    {"EndUpdateResourceA.handle.keep.four", EndUpdateResourceA, 2, TRUE, {0x1004u, 0}},
    {"EndUpdateResourceA.handle.high", EndUpdateResourceA, 2, TRUE, {0x80000000u, 1}},
    {"UpdateResourceA.handle.sizes.order", UpdateResourceA, 6, TRUE, {BAD, KERNEL, KERNEL, 0, 0, 4}},
    {"UpdateResourceW.handle.sizes", UpdateResourceW, 6, TRUE, {BAD, TEXT, TEXT, 0, 0, 4}},
    {"UpdateResourceA.handle.empty", UpdateResourceA, 6, TRUE, {BAD, TEXT, TEXT, 0, ROOM, 0}},
    {"LookupAccountSidA.sid.null", LookupAccountSidA, 7, TRUE, {0, 0, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountSidA.sid.kernel", LookupAccountSidA, 7, TRUE, {0, KERNEL, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountSidA.name_size.null", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, ROOM, 0, ROOM, LARGE, ROOM}},
    {"LookupAccountSidA.domain_size.null", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, ROOM, LARGE, ROOM, 0, ROOM}},
    {"LookupAccountSidA.name.kernel", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, KERNEL, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountSidA.use.null", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, ROOM, LARGE, ROOM, LARGE2, 0}},
    {"LookupAccountSidA.system.kernel", LookupAccountSidA, 7, TRUE, {KERNEL, SYSTEMSID, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountNameA.name.null", LookupAccountNameA, 7, TRUE, {0, 0, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountNameA.name.kernel", LookupAccountNameA, 7, TRUE, {0, KERNEL, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountNameA.sid_size.null", LookupAccountNameA, 7, TRUE, {0, TEXTSYSTEMNAME, ROOM, 0, ROOM, LARGE, ROOM}},
    {"LookupAccountNameA.sid.null", LookupAccountNameA, 7, TRUE, {0, TEXTSYSTEMNAME, 0, LARGE, ROOM, LARGE2, ROOM}},
    {"LookupAccountNameA.domain.null", LookupAccountNameA, 7, TRUE, {0, TEXTSYSTEMNAME, ROOM, LARGE, 0, LARGE2, ROOM}},
    {"LookupAccountNameA.use.null", LookupAccountNameA, 7, TRUE, {0, TEXTSYSTEMNAME, ROOM, LARGE, ROOM, LARGE2, 0}},
    {"LookupPrivilegeNameA.luid.null", LookupPrivilegeNameA, 4, TRUE, {0, 0, ROOM, LARGE}},
    {"LookupPrivilegeNameA.size.null", LookupPrivilegeNameA, 4, TRUE, {0, PRIVILEGELUID, ROOM, 0}},
    {"LookupPrivilegeNameA.name.null", LookupPrivilegeNameA, 4, TRUE, {0, PRIVILEGELUID, 0, LARGE}},
    {"GetUserNameW.size.null", GetUserNameW, 2, TRUE, {ROOM, 0}},
    {"GetUserNameW.name.null", GetUserNameW, 2, TRUE, {0, LARGE}},
    {"GetUserNameW.name.kernel", GetUserNameW, 2, TRUE, {KERNEL, LARGE}},
    {"LookupAccountSidA.domain.kernel", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, ROOM, LARGE, KERNEL, LARGE2, SIZE}},
    {"LookupAccountSidA.name.kernel.use", LookupAccountSidA, 7, TRUE, {0, SYSTEMSID, KERNEL, LARGE, ROOM, LARGE2, SIZE}},
    {"LookupAccountSidA.sid.invalid", LookupAccountSidA, 7, TRUE, {0, BAD, ROOM, LARGE, ROOM, LARGE2, ROOM}},
    {"SetEntriesInAclW.list.null", SetEntriesInAclW, 4, TRUE, {1, 0, 0, ROOM}},
    {"SetEntriesInAclW.list", SetEntriesInAclW, 4, TRUE, {1, BAD, 0, ROOM}},
    {"SetEntriesInAclW.old", SetEntriesInAclW, 4, TRUE, {0, 0, BAD, ROOM}},
    {"SetEntriesInAclW.old.kernel", SetEntriesInAclW, 4, TRUE, {1, ENTRY, KERNEL, ROOM}},
    {"SetEntriesInAclW.out.null", SetEntriesInAclW, 4, TRUE, {1, ENTRY, 0, 0}},
    {"SetEntriesInAclW.out", SetEntriesInAclW, 4, TRUE, {1, ENTRY, 0, BAD}},
    {"SetEntriesInAclW.out.nothing", SetEntriesInAclW, 4, TRUE, {0, 0, 0, BAD}},
    {"SetEntriesInAclW.sid.null", SetEntriesInAclW, 4, TRUE, {1, ENTRYSIDNULL, 0, ROOM}},
    {"SetEntriesInAclW.sid", SetEntriesInAclW, 4, TRUE, {1, ENTRYSIDBAD, 0, ROOM}},
    {"SetEntriesInAclW.name.null", SetEntriesInAclW, 4, TRUE, {1, ENTRYNAMENULL, 0, ROOM}},
    {"SetEntriesInAclW.name", SetEntriesInAclW, 4, TRUE, {1, ENTRYNAMEBAD, 0, ROOM}},
    {"SetEntriesInAclW.objects", SetEntriesInAclW, 4, TRUE, {1, ENTRYOBJECTSBAD, 0, ROOM}},
    {"OpenThreadToken.none.out.null", OpenThreadToken, 4, TRUE, {0xFFFFFFFEu, 8, 0, 0}},
    {"OpenThreadToken.none.out", OpenThreadToken, 4, TRUE, {0xFFFFFFFEu, 8, 0, BAD}},
    {"ImpersonateSelf", ImpersonateSelf, 1, TRUE, {2}},
    {"OpenThreadToken.out.null", OpenThreadToken, 4, TRUE, {0xFFFFFFFEu, 8, 0, 0}},
    {"OpenThreadToken.out", OpenThreadToken, 4, TRUE, {0xFFFFFFFEu, 8, 0, BAD}},
    {"OpenThreadToken.thread.out", OpenThreadToken, 4, TRUE, {OPENED, 8, 0, BAD}},
    {"DuplicateToken.out.null", DuplicateToken, 3, TRUE, {TOKEN, 2, 0}},
    {"DuplicateToken.out", DuplicateToken, 3, TRUE, {TOKEN, 2, BAD}},
    {"DuplicateToken.token.out", DuplicateToken, 3, TRUE, {OPENED, 2, BAD}},
    {"DuplicateToken.level.out", DuplicateToken, 3, TRUE, {TOKEN, 4, BAD}},
    {"DuplicateTokenEx.out.null", DuplicateTokenEx, 6, TRUE, {TOKEN, 0, 0, 2, 2, 0}},
    {"DuplicateTokenEx.out", DuplicateTokenEx, 6, TRUE, {TOKEN, 0, 0, 2, 2, BAD}},
    {"DuplicateTokenEx.attributes", DuplicateTokenEx, 6, TRUE, {TOKEN, 0, BAD, 2, 2, ROOM}},
    {"DuplicateTokenEx.kind.out", DuplicateTokenEx, 6, TRUE, {TOKEN, 0, 0, 2, 3, BAD}},
    {"MapGenericMask.mask.null", MapGenericMask, 2, FALSE, {0, ROOM}},
    {"MapGenericMask.generic.mapping.null", MapGenericMask, 2, FALSE, {ROOM, 0}},
    {"MapGenericMask.plain.mapping.null", MapGenericMask, 2, FALSE, {LARGE, 0}},
    {"OpenProcessToken.out.null", OpenProcessToken, 3, TRUE, {0xFFFFFFFFu, 8, 0}},
    {"OpenProcessToken.out", OpenProcessToken, 3, TRUE, {0xFFFFFFFFu, 8, BAD}},
    {"OpenProcessToken.process.out", OpenProcessToken, 3, TRUE, {0, 8, BAD}},
};

static const Case *now;
static DWORD arguments[7];
static DWORD answered;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    (void)ctx;
    seen = *record;
    calls++;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void call(void) {
    const DWORD *a = arguments;
    SetLastError(MARK);
    switch (now->count) {
    case 1:
        answered = ((One)now->function)(a[0]);
        break;
    case 2:
        answered = ((Two)now->function)(a[0], a[1]);
        break;
    case 3:
        answered = ((Three)now->function)(a[0], a[1], a[2]);
        break;
    case 4:
        answered = ((Four)now->function)(a[0], a[1], a[2], a[3]);
        break;
    case 5:
        answered = ((Five)now->function)(a[0], a[1], a[2], a[3], a[4]);
        break;
    case 6:
        answered = ((Six)now->function)(a[0], a[1], a[2], a[3], a[4], a[5]);
        break;
    default:
        answered = ((Seven)now->function)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
        break;
    }
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rawptrk: start\r\n");
    SetErrorMode(1);
    entries[0][7] = (DWORD)system_sid;
    PLACES[OPENED - PLACE] = (DWORD *)CreateEventA(NULL, TRUE, FALSE, NULL);
    PLACES[GUARDED - PLACE] = VirtualAlloc(NULL, 4096, 0x3000u, 4);
    {
        DWORD token = 0;
        OpenProcessToken(0xFFFFFFFFu, 0xAu, (DWORD)&token);
        PLACES[TOKEN - PLACE] = (DWORD *)token;
    }
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        Registration frame;
        DWORD error;
        DWORD old;
        now = CASES + i;
        room[0] = UNSET;
        large = large2 = 100;
        for (j = 0; j < now->count; j++) {
            DWORD value = now->arguments[j];
            arguments[j] = value - PLACE < sizeof PLACES / sizeof PLACES[0] ? (DWORD)PLACES[value - PLACE] : value;
        }
        VirtualProtect(PLACES[GUARDED - PLACE], 4096, 0x104, &old);
        put(now->name);
        if (attempt(&frame, on_fault, call) == 0) {
            error = GetLastError();
            put_value(now->shown ? " result" : " nonzero", now->shown ? answered : answered != 0);
            put_value(" error", error);
        } else {
            put_value(" raised", seen.code);
            put_value(" write", seen.info[0]);
            if (seen.info[1] - (DWORD)PLACES[GUARDED - PLACE] < 4096) {
                put(" at=guarded");
            } else {
                put_value(" at", seen.info[1]);
            }
        }
        put(room[0] == UNSET ? " kept" : " written");
        put("\r\n");
    }
    put("rawptrk: end\r\n");
    ExitProcess(42);
}
