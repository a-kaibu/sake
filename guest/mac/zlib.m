// zlib の `crc32` と `inflate`。
typedef unsigned long word;
extern int printf(const char *, ...);
extern void *memset(void *, int, word);
extern word crc32(word, const void *, unsigned);
extern const char *zlibVersion(void);
typedef struct {
    const unsigned char *next_in; unsigned avail_in; word total_in;
    unsigned char *next_out; unsigned avail_out; word total_out;
    const char *msg; void *state; void *zalloc; void *zfree; void *opaque;
    int data_type; word adler; word reserved;
} Stream;
extern int inflateInit_(Stream *, const char *, int);
extern int inflate(Stream *, int);
extern int inflateEnd(Stream *);

static const unsigned char sample[] = {0x78,0x9c,0x2b,0x4e,0xcc,0x4e,0x55,0xc8,0x4d,0x4c,0x56,0xc8,0xcc,0x4b,0xcb,0x49,0x2c,0x49,0x55,0x28,0x4a,0x4d,0xce,0x2f,0x4a,0xd1,0x53,0x28,0x1e,0x48,0x09,0x06,0x46,0x26,0x66,0x16,0x56,0x36,0x76,0x0e,0x4e,0x2e,0x6e,0x1e,0x5e,0x3e,0x7e,0x01,0x41,0x21,0x61,0x11,0x51,0x31,0x71,0x09,0x49,0x29,0x69,0x19,0x59,0x39,0x79,0x00,0x94,0x4d,0x37,0x4f};
static unsigned char out[512];

static void said(const char *what, Stream *s, int result) {
    printf("%s %d in %u %lu out %u %lu adler %lx type %d msg %s\n", what, result, s->avail_in, s->total_in, s->avail_out, s->total_out, s->adler, s->data_type, s->msg ? s->msg : "-");
}

static unsigned total(const unsigned char *bytes, unsigned length) {
    unsigned sum = 0;
    for (unsigned i = 0; i < length; i++) sum = sum * 31 + bytes[i];
    return sum;
}

static void start(Stream *s, const unsigned char *in, unsigned length, unsigned room) {
    memset(s, 0, sizeof *s);
    int result = inflateInit_(s, "1.2.12", (int)sizeof *s);
    s->next_in = in;
    s->avail_in = length;
    s->next_out = out;
    s->avail_out = room;
    said("init", s, result);
}

static void checksums(void) {
    printf("crc %lx %lx %lx %lx %lx\n", crc32(0, 0, 0), crc32(0, "hello", 5), crc32(crc32(0, "hel", 3), "lo", 2), crc32(123, 0, 5), crc32(123, "x", 0));
    printf("version %s\n", zlibVersion());
    printf("size %d\n", (int)sizeof(Stream));
}

static void streams(void) {
    Stream s;
    memset(&s, 0, sizeof s);
    printf("badversion %d %d %d\n", inflateInit_(&s, "2.0", (int)sizeof s), inflateInit_(&s, "1.2.12", 8), inflateInit_(0, "1.2.12", (int)sizeof s));
    start(&s, sample, sizeof sample, sizeof out);
    said("whole", &s, inflate(&s, 0));
    printf("data %u\n", total(out, 512 - s.avail_out));
    said("again", &s, inflate(&s, 0));
    printf("end %d", inflateEnd(&s));
    printf(" %d", inflateEnd(&s));
    printf(" %d\n", inflate(&s, 0));
    start(&s, sample, 0, 16);
    said("empty", &s, inflate(&s, 0));
    for (int i = 0; i < 40; i++) {
        s.avail_in = s.total_in + 10 > sizeof sample ? sizeof sample - s.total_in : 10;
        s.next_out = out;
        s.avail_out = 16;
        int result = inflate(&s, 0);
        said("step", &s, result);
        printf("data %u\n", total(out, 16 - s.avail_out));
        if (result != 0) break;
    }
    inflateEnd(&s);
    start(&s, sample, sizeof sample, 100);
    said("finishsmall", &s, inflate(&s, 4));
    s.avail_out = 400;
    said("finishrest", &s, inflate(&s, 4));
    inflateEnd(&s);
    start(&s, (const unsigned char *)"\x79\x9c\x00", 3, sizeof out);
    said("header", &s, inflate(&s, 0));
    said("headeragain", &s, inflate(&s, 0));
    inflateEnd(&s);
    static unsigned char broken[sizeof sample];
    for (word i = 0; i < sizeof sample; i++) broken[i] = sample[i];
    broken[sizeof sample - 1] ^= 1;
    start(&s, broken, sizeof broken, sizeof out);
    said("check", &s, inflate(&s, 0));
    inflateEnd(&s);
    start(&s, sample, sizeof sample, sizeof out);
    s.next_out = 0;
    said("nowhere", &s, inflate(&s, 0));
    inflateEnd(&s);
}

int main(void) {
    checksums();
    streams();
    return 0;
}
