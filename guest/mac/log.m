// NSLog、プロセスの名前、束のリソースが無いときの訳の文字列。期待する値は kikizake の組 objc の appkit-mainmenu。
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSProcessInfo : NSObject
+ (NSProcessInfo *)processInfo;
- (NSString *)processName;
@end
@interface NSBundle : NSObject
+ (NSBundle *)mainBundle;
- (NSString *)localizedStringForKey:(NSString *)key value:(NSString *)value table:(NSString *)table;
@end
void NSLog(NSString *format, ...);
int printf(const char *, ...);
int fflush(void *);

static const char *localized(NSString *key, NSString *value) {
    return [[[NSBundle mainBundle] localizedStringForKey:key value:value table:0] UTF8String];
}

int main(void) {
    NSLog(@"MainMenu/File/New");
    NSLog(@"already\n");
    NSLog(@"%@ %@ %d %d %d %d %d %d", @"two", @"words", 1, 2, 3, 4, 5, 6);
    printf("process [%s] same %d %d\n", [[[NSProcessInfo processInfo] processName] UTF8String],
           [NSProcessInfo processInfo] == [NSProcessInfo processInfo], [NSBundle mainBundle] == [NSBundle mainBundle]);
    printf("localized [%s]\n", localized(@"About %@", @""));
    printf("localized value nil [%s]\n", localized(@"New", 0));
    printf("localized value [%s]\n", localized(@"New", @"Other"));
    return fflush(0);
}
