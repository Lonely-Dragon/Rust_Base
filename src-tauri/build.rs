fn main() {
    tauri_build::build();

    // ── 可选：要求管理员权限（参考 txgxgj-desktop 的做法）────────────
    // 需要时用下面这段替换上面的 tauri_build::build()：
    //
    // use tauri_build::WindowsAttributes;
    //
    // tauri_build::try_build(
    //     tauri_build::Attributes::new()
    //         .windows_attributes(WindowsAttributes::new().app_manifest(
    //             r#"
    // <assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    //   <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    //     <security>
    //       <requestedPrivileges>
    //         <requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>
    //       </requestedPrivileges>
    //     </security>
    //   </trustInfo>
    // </assembly>
    // "#,
    //         )),
    // )
    // .expect("failed to run tauri-build");
    //
    // 注意：替换 manifest 会丢失 Tauri 默认 manifest 中的 DPI/兼容性声明，
    // 如需保留请把默认 manifest 内容合并进来一起声明。
}
