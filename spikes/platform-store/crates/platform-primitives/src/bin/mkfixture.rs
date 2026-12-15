fn main() {
    let a: Vec<String> = std::env::args().collect();
    let root = std::path::PathBuf::from(&a[1]);
    std::fs::create_dir_all(&root).unwrap();
    let n: u64 = a[2].parse().unwrap();
    let (b, d) = platform_primitives::scan::make_tree(&root, n);
    println!("{n} files, {b} bytes in {d:?}");
}
