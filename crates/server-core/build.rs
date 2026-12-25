//! The migrations are built into the program. Cargo has to look again when a file is added.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
