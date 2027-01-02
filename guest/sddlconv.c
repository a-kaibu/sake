/*
 * SDDL の文字列から自己相対の記述子への変換 (advapi32 の ConvertStringSecurityDescriptorToSecurityDescriptorA と W)。
 * 成れば大きさと記述子のバイトを、失敗なら最後のエラーを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI ConvertStringSecurityDescriptorToSecurityDescriptorA(const char *text, DWORD revision, unsigned char **descriptor, DWORD *size);
IMPORT BOOL WINAPI ConvertStringSecurityDescriptorToSecurityDescriptorW(const WCHAR *text, DWORD revision, unsigned char **descriptor, DWORD *size);
IMPORT void *WINAPI LocalFree(void *block);

#define MARK 1234u

static void dump(const unsigned char *bytes, DWORD size) {
    static const char digits[] = "0123456789abcdef";
    char pair[3];
    DWORD i;
    for (i = 0; i < size; i++) {
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 15];
        pair[2] = 0;
        put(pair);
    }
}

static void convert(const char *text, DWORD revision) {
    unsigned char *descriptor = (unsigned char *)1;
    DWORD size = 0x5555;
    BOOL ok;
    DWORD error;
    SetLastError(MARK);
    ok = ConvertStringSecurityDescriptorToSecurityDescriptorA(text, revision, &descriptor, &size);
    error = GetLastError();
    put("[");
    put(text);
    put("] ");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    if (ok) {
        put(" size=");
        put_hex(size);
        put(" ");
        dump(descriptor, size);
        LocalFree(descriptor);
    } else {
        put(" kept=");
        put_hex(descriptor == (unsigned char *)1);
        put_hex(descriptor == 0);
        put_hex(size == 0x5555);
        put(" size=");
        put_hex(size);
    }
    put("\r\n");
}

static const char *const aliases[] = {"WD", "CO", "CG", "OW", "AN", "AU", "SY", "LS", "NS", "BA", "BU", "BG", "PU", "AO", "SO", "PO", "BO", "RE", "RU", "RD", "NO", "IU", "SU", "NU", "RC", "WR", "PS", "ER", "IS", "CY", "MU", "LU", "CD", "AC", "HA", "AA", "RA", "ES", "MS", "RM", "LW", "ME", "MP", "HI", "SI", "UD", "LA", "LG", "DA", "DU", "DG", "DC", "DD", "SA", "EA", "PA", "CA", "RS", "EK", "KA", "RO", "AS", "SS", "XX"};

static const char *const rights[] = {"GA", "GR", "GW", "GX", "RC", "SD", "WD", "WO", "RP", "WP", "CC", "DC", "LC", "SW", "LO", "DT", "CR", "FA", "FR", "FW", "FX", "KA", "KR", "KW", "KX", "NR", "NW", "NX", "0x1f01ff", "0X10", "16", "010", "FRFW", "GRGWGX", "ZZ", "0x", "0x100000000"};

static const char *const whole[] = {
    "", "D:", "S:", "O:BA", "G:SY", "O:BAG:SY", "D:P", "D:AI", "D:AR", "D:PAI", "D:PARAI", "D:NO_ACCESS_CONTROL", "S:AI", "D:(A;;GA;;;WD)", "D:(D;;GA;;;WD)", "D:(A;OI;GA;;;WD)", "D:(A;CI;GA;;;WD)", "D:(A;NP;GA;;;WD)", "D:(A;IO;GA;;;WD)", "D:(A;ID;GA;;;WD)", "D:(A;OICIIONPID;GA;;;WD)", "D:(A;CIOI;;;;WD)", "D:(A;;;;;S-1-5-32-544)", "D:(A;;GA;;;S-1-1)", "D:(A;;GA;;;S-1-5)", "D:(A;;FA;;;BA)(A;;FR;;;WD)(D;;FW;;;BG)", "O:SYG:SYD:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICIIO;GA;;;CO)(A;OICI;0x1200a9;;;BU)", "G:BAO:SY", "D:(A;;GA;;;WD)O:BA", "S:(AU;SAFA;GA;;;WD)", "S:(AU;SA;GA;;;WD)D:(A;;GA;;;WD)", "D:(A;;GA;;;WD)S:(ML;;NW;;;LW)", "S:(ML;;NWNRNX;;;ME)", "S:P(ML;CIOI;NW;;;HI)", "D:(AU;;GA;;;WD)", "S:(A;;GA;;;WD)", "D:(A;SA;GA;;;WD)", "D:(OA;;CR;00299570-246d-11d0-a768-00aa006e0529;;WD)", "D:(A;;GA;00299570-246d-11d0-a768-00aa006e0529;;WD)", "D:(XA;;FX;;;WD;(@User.Title==\"x\"))", "D:(A;;GA;;;WD", "D:A;;GA;;;WD)", "D:(A;;GA;;WD)", "D:(A;;GA;;;WD;)", "D:(A;;GA;;;)", "D:(;;GA;;;WD)", "D:(Q;;GA;;;WD)", "D:(A;ZZ;GA;;;WD)", "D:(A;;GA;;;WD)x", "X:BA", "O:", "O:ZZ", "O:S-1-5-21-1-2-3-500", "o:ba", "d:(a;;ga;;;wd)", "D:(A;;ga;;;Wd)", " D:(A;;GA;;;WD)", "D: (A;;GA;;;WD)", "D:( A ; ; GA ; ; ; WD )", "D:(A;;GA;;;WD) ", "O:BA O:BA", "O:BAO:BA", "D:D:", "D:(a;;GA;;;WD)", "D:(A;oi;GA;;;WD)", "D:p", "D:ai", "D:no_access_control", "O:s-1-1-0", "D:PNO_ACCESS_CONTROL", "D:NO_ACCESS_CONTROLP", "D:NO_ACCESS_CONTROL(A;;GA;;;WD)", "D:(A;;GA;;;WD)(A;;GA;;;WD", "D:(A;;GRGA0x1;;;WD)", "D:(OA;;CR;;;WD)", "D:(OA;;CR;;bf967a86-0de6-11d0-a285-00aa003049e2;WD)", "S:(ML;;GA;;;LW)", "S:(AU;SAFA;GA;;;WD)(ML;;NW;;;LW)", "O:BA ", "O: BA", "O :BA", "O:BA G:SY"};

void entry(void) {
    static const WCHAR wide[] = {'D', ':', '(', 'A', ';', ';', 'G', 'A', ';', ';', ';', 'W', 'D', ')', 0};
    static char text[64];
    unsigned char *descriptor;
    DWORD i;
    DWORD j;
    DWORD size;
    BOOL ok;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(whole) / sizeof(whole[0]); i++) {
        convert(whole[i], 1);
    }
    for (i = 0; i < sizeof(aliases) / sizeof(aliases[0]); i++) {
        static const char head[] = "O:";
        for (j = 0; head[j] != 0; j++) {
            text[j] = head[j];
        }
        text[2] = aliases[i][0];
        text[3] = aliases[i][1];
        text[4] = 0;
        convert(text, 1);
    }
    for (i = 0; i < sizeof(rights) / sizeof(rights[0]); i++) {
        static const char head[] = "D:(A;;";
        static const char tail[] = ";;;WD)";
        DWORD used = 0;
        for (j = 0; head[j] != 0; j++) {
            text[used++] = head[j];
        }
        for (j = 0; rights[i][j] != 0; j++) {
            text[used++] = rights[i][j];
        }
        for (j = 0; tail[j] != 0; j++) {
            text[used++] = tail[j];
        }
        text[used] = 0;
        convert(text, 1);
    }
    convert("D:(A;;GA;;;WD)", 0);
    convert("D:(A;;GA;;;WD)", 2);
    SetLastError(MARK);
    ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(wide, 1, &descriptor, 0);
    put("wide_no_size=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
    ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(0, 1, &descriptor, &size);
    put("null_text=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
    ok = ConvertStringSecurityDescriptorToSecurityDescriptorW(wide, 1, 0, &size);
    put("null_out=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    ExitProcess(42);
}
