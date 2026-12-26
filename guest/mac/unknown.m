// クラスに無いセレクタを送る。macOS は NSException で終わる。
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)new;
- (instancetype)init;
@end

int printf(const char *, ...);

@interface NSObject (Undeclared)
- (void)fly;
@end

int main(void) {
    NSObject *thing = [NSObject new];
    printf("before\n");
    [thing fly];
    printf("after\n");
    return 0;
}
