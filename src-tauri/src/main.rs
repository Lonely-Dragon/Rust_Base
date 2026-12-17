// Windows GUI 子系统：启动时不弹控制台窗口（debug 构建也一样，日志看前端「日志」页）。
// 代价：debug 构建里的 println!/eprintln! 不再有地方显示；需要时临时改回 cfg_attr(not(debug_assertions), ...)。
#![windows_subsystem = "windows"]

fn main() {
    desktop_template_lib::run()
}
