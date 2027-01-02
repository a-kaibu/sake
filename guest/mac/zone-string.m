// 地域の時間帯の名前を CoreFoundation から引く (`CFTimeZoneCopySystem` と `CFString`)。
typedef unsigned long word;
typedef struct { long location, length; } Range;

extern int printf(const char *, ...);
extern const void *CFTimeZoneCopySystem(void);
extern const void *CFTimeZoneGetName(const void *);
extern long CFStringGetLength(const void *);
extern const char *CFStringGetCStringPtr(const void *, unsigned);
extern long CFStringGetBytes(const void *, Range, unsigned, unsigned char, unsigned char, unsigned char *, long, long *);
extern void CFRelease(const void *);

int main(void) {
    const void *zone = CFTimeZoneCopySystem();
    const void *name = CFTimeZoneGetName(zone);
    long length = CFStringGetLength(name);
    const char *direct = CFStringGetCStringPtr(name, 0x08000100);
    printf("length %ld\ndirect %s\n", length, direct ? direct : "(null)");
    unsigned char room[64] = {0};
    long used = -1;
    Range all = {0, length};
    long got = CFStringGetBytes(name, all, 0x08000100, 0, 0, room, sizeof room, &used);
    printf("bytes %ld %ld %s\n", got, used, (char *)room);
    got = CFStringGetBytes(name, all, 0x08000100, 0, 0, 0, 0, &used);
    printf("measured %ld %ld\n", got, used);
    unsigned char two[2];
    got = CFStringGetBytes(name, all, 0x08000100, 0, 0, two, 2, &used);
    printf("short %ld %ld\n", got, used);
    CFRelease(zone);
    return 0;
}
