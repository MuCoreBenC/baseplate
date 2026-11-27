//! 工作台入口：初始化运行环境后开窗。
//!
//! 这里刻意只有三行 —— 业务在 `bp_workbench_lib`（搬来的编辑内核 + bp-core 的版本域）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let boot = bp_workbench_lib::boot::Runtime::initialize().expect("运行环境初始化失败");
    bp_workbench_lib::run(boot);
}
