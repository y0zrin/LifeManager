// コマンドで使う Life Manager（#308）。コンソールで動くプログラムなので、windows_subsystem は付けない。
// インストーラーが、このコピーを lm.exe として作る（windows/hooks.nsh）
#[cfg(not(target_os = "android"))]
fn main() {
    std::process::exit(life_manager_lib::cli::main());
}

#[cfg(target_os = "android")]
fn main() {}
