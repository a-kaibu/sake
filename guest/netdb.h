/* ws2_32 の名前の表を引くゲストの共通の宣言と書き出し。 */
#include "out.h"

typedef struct {
    unsigned short version;
    unsigned char rest[400];
} WSADATA;

typedef struct {
    char *name;
    char **aliases;
    short type;
    short length;
    char **addresses;
} HOSTENT;

typedef struct {
    char *name;
    char **aliases;
#ifdef _WIN64
    char *protocol;
    short port;
#else
    short port;
    char *protocol;
#endif
} SERVENT;

typedef struct {
    char *name;
    char **aliases;
    short number;
} PROTOENT;

IMPORT int WINAPI WSAStartup(unsigned short version, WSADATA *data);
IMPORT int WINAPI WSACleanup(void);
IMPORT void WINAPI WSASetLastError(int error);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT HOSTENT *WINAPI gethostbyname(const char *name);
IMPORT HOSTENT *WINAPI gethostbyaddr(const void *address, int length, int type);
IMPORT SERVENT *WINAPI getservbyname(const char *name, const char *protocol);
IMPORT SERVENT *WINAPI getservbyport(int port, const char *protocol);
IMPORT PROTOENT *WINAPI getprotobyname(const char *name);
IMPORT PROTOENT *WINAPI getprotobynumber(int number);
IMPORT unsigned short WINAPI htons(unsigned short value);
IMPORT int WINAPI gethostname(char *name, int length);

#define MARK 1234

static void text(const char *label, const char *value) {
    put(label);
    put("=");
    put(value);
    put("\r\n");
}

static void error_line(void) {
    line("  error", (DWORD)WSAGetLastError());
    WSASetLastError(MARK);
}
