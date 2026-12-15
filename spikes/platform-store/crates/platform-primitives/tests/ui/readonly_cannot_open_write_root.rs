use platform_primitives::caps::WriteRoot;
fn scan() {
    // no WriteAuthority value available to a read-only service
    let _w = WriteRoot::open(std::path::Path::new("."));
}
fn main() {}
