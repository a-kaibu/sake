// The screen a window covering it is made for, the block that walks the screens, the level that covers
// everything, an attributed string and releasing displays that were never captured. A part of
// appkit-screen.m, whose lines these are. Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
- (NSUInteger)length;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
- (void)enumerateObjectsUsingBlock:(void (^)(id object, NSUInteger index, BOOL *stop))block;
@end
@interface NSDictionary : NSObject
+ (NSDictionary *)dictionaryWithObject:(id)object forKey:(id)key;
@end
@interface NSAttributedString : NSObject
- (instancetype)initWithString:(NSString *)string attributes:(NSDictionary *)attributes;
- (NSString *)string;
- (NSUInteger)length;
@end
@interface NSColor : NSObject
+ (NSColor *)whiteColor;
@end
@interface NSScreen : NSObject
+ (NSArray *)screens;
+ (NSScreen *)mainScreen;
- (NSRect)frame;
- (NSRect)visibleFrame;
- (double)backingScaleFactor;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

extern NSString *const NSForegroundColorAttributeName;
int CGShieldingWindowLevel(void);
int CGReleaseAllDisplays(void);
int printf(const char *, ...);

static void rect(const char *name, NSRect r) {
    printf("%s %.17g %.17g %.17g %.17g\n", name, r.x, r.y, r.width, r.height);
}

int main(void) {
    [NSApplication sharedApplication];
    printf("attribute name %s\n", [NSForegroundColorAttributeName UTF8String]);
    printf("shielding level %d\n", CGShieldingWindowLevel());
    NSArray *screens = [NSScreen screens];
    printf("screens %lu\n", [screens count]);
    [screens enumerateObjectsUsingBlock:^(id screen, NSUInteger index, BOOL *stop) {
        printf("screen %lu stop %d main %d\n", index, *stop, screen == [NSScreen mainScreen]);
        rect(" frame", [screen frame]);
        rect(" visible", [screen visibleFrame]);
        printf(" scale %.17g\n", [screen backingScaleFactor]);
    }];
    NSDictionary *white = [NSDictionary dictionaryWithObject:[NSColor whiteColor] forKey:NSForegroundColorAttributeName];
    NSAttributedString *letter = [[NSAttributedString alloc] initWithString:@"H" attributes:white];
    printf("attributed [%s] %lu\n", [[letter string] UTF8String], [letter length]);
    printf("release %d\n", CGReleaseAllDisplays());
    return 0;
}
