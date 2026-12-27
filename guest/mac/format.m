// What +[NSString stringWithFormat:] makes of the directives: the C ones, %@, and text outside ASCII
// in the format, in a %s argument and in an object. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
+ (instancetype)stringWithFormat:(NSString *)format, ...;
+ (instancetype)stringWithUTF8String:(const char *)bytes;
- (const char *)UTF8String;
- (NSUInteger)length;
- (unsigned short)characterAtIndex:(NSUInteger)index;
@end
@interface NSAutoreleasePool : NSObject
@end

int printf(const char *, ...);

// The characters, so that bytes a %s argument turns into are seen as they are.
static void show(const char *name, NSString *made) {
    printf("%s %lu:", name, [made length]);
    for (NSUInteger at = 0; at < [made length]; at++) {
        printf(" %04x", [made characterAtIndex:at]);
    }
    printf("\n");
}

int main(void) {
    @autoreleasepool {
        show("plain", [NSString stringWithFormat:@"clicked"]);
        show("int", [NSString stringWithFormat:@"%d|%i|%u|%x|%X|%o", -5, 7, -1, 255, 255, 8]);
        show("width", [NSString stringWithFormat:@"[%5d][%-5d][%05d][%+d][% d][%.3d]", 42, 42, 42, 42, 42, 7]);
        show("long", [NSString stringWithFormat:@"%ld|%lu|%lld|%zu|%hd|%hhd", -1L, -1L, 1LL << 40, (unsigned long)3, 70000, 200]);
        show("double", [NSString stringWithFormat:@"%f|%.2f|%e|%g|%8.3f", 1.5, 2.345, 1234.5, 0.0001, -3.14159]);
        show("percent", [NSString stringWithFormat:@"100%% %c%c", 'o', 'k']);
        show("string", [NSString stringWithFormat:@"[%s][%6s][%-6s][%.2s]", "abc", "abc", "abc", "abc"]);
        show("null-string", [NSString stringWithFormat:@"[%s]", (char *)0]);
        show("high-string", [NSString stringWithFormat:@"[%s]", "\xc3\xa9\x80\xff"]);
        show("high-char", [NSString stringWithFormat:@"[%c]", 0xe9]);
        static char high[129];
        for (int at = 0; at < 128; at++) {
            high[at] = (char)(0x80 + at);
        }
        high[128] = 0;
        show("every-high-string", [NSString stringWithFormat:@"%s", high]);
        for (int at = 0x80; at < 0x100; at += 8) {
            show("high-chars", [NSString stringWithFormat:@"%c%c%c%c%c%c%c%c", at, at + 1, at + 2, at + 3, at + 4, at + 5, at + 6, at + 7]);
        }
        show("high-width", [NSString stringWithFormat:@"[%3s][%-3s][%.1s][%3c][%-3c]", "\x80\x81", "\x80\x81", "\x80\x81", 0xe9, 0xe9]);
        show("wide-format-width", [NSString stringWithFormat:@"é[%3s][%3d]é", "a", 1]);
        show("nul-char", [NSString stringWithFormat:@"a%cb", 0]);
        show("unicode-format", [NSString stringWithFormat:@"é€ %d 😀", 1]);
        show("object", [NSString stringWithFormat:@"[%@]", @"abc"]);
        show("object-wide", [NSString stringWithFormat:@"[%@]", [NSString stringWithUTF8String:"é€😀"]]);
        show("object-nil", [NSString stringWithFormat:@"[%@]", (id)0]);
        show("object-width", [NSString stringWithFormat:@"[%5@][%-5@][%.1@]", @"ab", @"ab", @"ab"]);
    }
    return 0;
}
