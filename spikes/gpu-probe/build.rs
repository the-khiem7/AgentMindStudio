fn main() {
    slint_build::compile("ui/probe.slint").unwrap();
    // The NVIDIA driver looks for the NvOptimusEnablement symbol in the export table of the exe.
    println!("cargo:rustc-link-arg-bin=gpu-probe-nv=/EXPORT:NvOptimusEnablement,DATA");
}

