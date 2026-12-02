fn main() {
    let directory = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let hash = sts2_srchash::hash_crate(&directory, &[("build.rs", directory.join("build.rs"))]);
    println!("cargo:rustc-env=STS2ENV_CAUSAL_DERIVE_HASH={hash}");
}
