//! Compiles the Slint UI definition (`ui/main.slint`) at build time.

fn main() {
    println!("cargo:rerun-if-changed=../../ui");
    if let Err(err) = slint_build::compile("../../ui/main.slint") {
        panic!("failed to compile ui/main.slint: {err}");
    }
}
