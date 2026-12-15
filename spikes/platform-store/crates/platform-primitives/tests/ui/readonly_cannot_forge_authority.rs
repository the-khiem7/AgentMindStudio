use platform_primitives::caps::{ReadRoot, WriteAuthority, WriteRoot};
fn scan(_root: &ReadRoot) {
    let auth = WriteAuthority(());
    let _w = WriteRoot::open(std::path::Path::new("."), &auth);
}
fn main() {}
