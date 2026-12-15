use platform_primitives::caps::ReadRoot;
fn scan(root: &ReadRoot) {
    root.replace("x.txt", b"data").unwrap();
}
fn main() {}
