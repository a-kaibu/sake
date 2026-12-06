/*
 * FILETIME と DOS の日時の縦断シナリオ (kernel32 の FileTimeToDosDateTime・DosDateTimeToFileTime)。吉里吉里2 は
 * 起動でファイルの時刻を DOS の日時にする。
 *
 * - FileTimeToDosDateTime: 1980-01-01 00:00:00 (下限)、その 1 秒前と 2 秒前、1 刻み・0.5 秒・4.5 秒・奇数の秒
 *   (2 秒の粒度への丸め)、端数のある時刻、2025 年の時刻、2107-12-31 23:59:58 (上限)、23:59:59、2108 年、
 *   ずっと先、0。答え、日付と時刻の出力、最後のエラー。
 * - DosDateTimeToFileTime: 上の日時の戻し、月 0・13・日 0・2 月 30 日・閏年と平年 (2001、2100) の 2 月 29 日・
 *   4 月 31 日・時 24・分 60・秒 30 (= 60 秒) の不正な値。
 *
 * 各行の前に最後のエラーを 1234 にし、出力は 0xEEEE で埋める。同じ実行ファイルを Windows 実機と sake で動かし、
 * 標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI FileTimeToDosDateTime(const DWORD *file_time, unsigned short *date, unsigned short *time);
IMPORT BOOL WINAPI DosDateTimeToFileTime(unsigned short date, unsigned short time, DWORD *file_time);

#define MARK 1234u
#define SECOND 10000000ull

static void to_dos(const char *name, unsigned long long value) {
    DWORD pair[2];
    unsigned short date = 0xEEEE;
    unsigned short time = 0xEEEE;
    BOOL ok;
    pair[0] = (DWORD)value;
    pair[1] = (DWORD)(value >> 32);
    SetLastError(MARK);
    ok = FileTimeToDosDateTime(pair, &date, &time);
    put(name);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(GetLastError());
    put(" date=");
    put_hex(date);
    put(" time=");
    put_hex(time);
    put("\r\n");
}

static void from_dos(const char *name, unsigned short date, unsigned short time) {
    DWORD pair[2];
    BOOL ok;
    pair[0] = 0xEEEEEEEEu;
    pair[1] = 0xEEEEEEEEu;
    SetLastError(MARK);
    ok = DosDateTimeToFileTime(date, time, pair);
    put(name);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(GetLastError());
    put(" high=");
    put_hex(pair[1]);
    put(" low=");
    put_hex(pair[0]);
    put("\r\n");
}

/* 1601-01-01 から 1980-01-01 までの 100 ナノ秒。 */
#define DOS_EPOCH 119600064000000000ull

static unsigned short dos_date(unsigned year, unsigned month, unsigned day) {
    return (unsigned short)((year - 1980) << 9 | month << 5 | day);
}

static unsigned short dos_time(unsigned hour, unsigned minute, unsigned second2) {
    return (unsigned short)(hour << 11 | minute << 5 | second2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dostime: start\r\n");
    to_dos("to.epoch", DOS_EPOCH);
    to_dos("to.before", DOS_EPOCH - SECOND);
    to_dos("to.before2", DOS_EPOCH - 2 * SECOND);
    to_dos("to.tick", DOS_EPOCH + 1);
    to_dos("to.half", DOS_EPOCH + SECOND / 2);
    to_dos("to.four_half", DOS_EPOCH + 4 * SECOND + SECOND / 2);
    to_dos("to.odd", DOS_EPOCH + 3 * SECOND);
    to_dos("to.fraction", DOS_EPOCH + 5 * SECOND + 9999999ull);
    to_dos("to.now", 134095000000000000ull);
    to_dos("to.last", 159992927980000000ull);
    to_dos("to.last_odd", 159992927990000000ull);
    to_dos("to.after", 159992928000000000ull);
    to_dos("to.far", 222527807990000000ull);
    to_dos("to.zero", 0);
    from_dos("from.epoch", dos_date(1980, 1, 1), 0);
    from_dos("from.odd", dos_date(1980, 1, 1), dos_time(0, 0, 1));
    from_dos("from.now", dos_date(2026, 12, 6), dos_time(23, 59, 29));
    from_dos("from.last", dos_date(2107, 12, 31), dos_time(23, 59, 29));
    from_dos("from.month0", dos_date(2000, 0, 1), 0);
    from_dos("from.month13", dos_date(2000, 13, 1), 0);
    from_dos("from.day0", dos_date(2000, 1, 0), 0);
    from_dos("from.feb30", dos_date(2001, 2, 30), 0);
    from_dos("from.feb29", dos_date(2000, 2, 29), 0);
    from_dos("from.feb29_2001", dos_date(2001, 2, 29), 0);
    from_dos("from.feb29_2100", dos_date(2100, 2, 29), 0);
    from_dos("from.apr31", dos_date(2001, 4, 31), 0);
    from_dos("from.hour24", dos_date(2000, 1, 1), dos_time(24, 0, 0));
    from_dos("from.minute60", dos_date(2000, 1, 1), dos_time(0, 60, 0));
    from_dos("from.second30", dos_date(2000, 1, 1), dos_time(0, 0, 30));
    put("dostime: exit\r\n");
    ExitProcess(42);
}
