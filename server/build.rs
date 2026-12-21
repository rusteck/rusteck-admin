//! Release builds embed `../web/dist` (see src/web.rs): rebuild when it changes, and say so when
//! it is missing. Debug builds read it at run time, so they watch nothing.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    let dist = std::path::Path::new("../web/dist");
    // A missing path counts as changed, so the check (and warning) repeats until it exists.
    println!("cargo:rerun-if-changed=../web/dist");
    if !dist.join("index.html").exists() {
        println!(
            "cargo:warning=web/dist not found: this binary will not include the front end \
             (run `pnpm build` in web/ first, or set STATIC_DIR at run time)"
        );
    }
}
