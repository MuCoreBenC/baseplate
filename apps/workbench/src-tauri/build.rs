fn main() {
    /* 构建指纹：工作台里「跑的是哪一版」只认这里编进去的三个值 */
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=BP_GIT_COMMIT={commit}");
    println!("cargo:rustc-env=BP_BUILD_TIER=workbench");
    println!("cargo:rerun-if-changed=../../../.git/HEAD");
    tauri_build::build()
}
