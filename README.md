# DOCX 解锁工具

移除 Word 文档「限制编辑」保护的本地工具,支持 Windows、macOS、Linux 桌面版与 Android 版。

## 功能

- **解除限制编辑**:移除 `word/settings.xml` 中的 `documentProtection` 元素,正文与格式保持不变
- **关闭修订跟踪**:可选同时移除 `trackRevisions` 开关
- **仅检测模式**:只检查文档是否存在保护设置,不改动文件
- **批量处理**:支持多选与拖放,逐个报告处理结果
- **自动备份**:处理前在同目录生成 `.bak` 副本(Android 上备份至应用数据目录)
- **完全本地**:所有处理在本机完成,不上传任何数据

> 注意:本工具只解除「限制编辑」,**不支持**破解文档打开密码。

## 技术栈

- [Tauri 2](https://tauri.app/)(Rust 后端 + 系统 WebView 前端)
- 前端为纯 HTML/CSS/JavaScript,无 npm 依赖、无需构建步骤
- DOCX 通过 `zip` crate 原地重写,仅替换 `word/settings.xml` 一个条目,其余内容与元数据不变

## 环境要求

- [Rust](https://rustup.rs/) 稳定版工具链
- Tauri CLI:`cargo install tauri-cli --locked`

## 桌面版构建

### Windows

1. 安装 [Visual Studio Build Tools](https://visualstudio.microsoft.com/zh-hans/visual-cpp-build-tools/),勾选「使用 C++ 的桌面开发」工作负载(MSVC + Windows SDK)
2. WebView2 Runtime:Windows 10/11 通常已自带,无需额外安装
3. 构建:

   ```sh
   cargo tauri build
   ```

   产物位于 `src-tauri/target/release/bundle/`:`nsis/` 下为 `.exe` 安装程序,`msi/` 下为 `.msi` 安装包。

### macOS

1. 安装 Xcode Command Line Tools:`xcode-select --install`
2. 构建:`cargo tauri build`
   产物:`src-tauri/target/release/bundle/dmg/` 与 `macos/`。

### Linux

1. 安装 WebKitGTK 与相关依赖(Debian/Ubuntu 示例):

   ```sh
   sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
     libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
   ```

   其他发行版依赖见 [Tauri 官方文档](https://tauri.app/start/prerequisites/)。
2. 构建:`cargo tauri build`
   产物:`src-tauri/target/release/bundle/deb/`、`appimage/`、`rpm/`。

## Android 版构建

### 1. 安装 Android 工具链

- [Android Studio](https://developer.android.com/studio)(内含 SDK Manager 与 JDK 17)
- 通过 SDK Manager 安装:
  - SDK Platform(API 37)与 Build-Tools
  - NDK
  - Platform-Tools(用于 `adb` 调试)
- 配置环境变量(Windows 示例,默认安装路径):

  ```powershell
  setx ANDROID_HOME "%LOCALAPPDATA%\Android\Sdk"
  setx NDK_HOME "%LOCALAPPDATA%\Android\Sdk\ndk\<版本号>"
  ```

  Linux/macOS 在 shell 配置中 export 对应路径。

### 2. 安装 Rust Android 编译目标

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

### 3. 初始化 Android 工程(仅首次)

本仓库已生成 `src-tauri/gen/android/`(应用 ID `com.unicom.docx_unprotect`,minSdk 24),无需再执行。若删除重建:

```sh
cargo tauri android init
```

### 4. 构建 APK

```sh
cargo tauri android build
```

- 产物为通用 APK(含 4 种 ABI),位于:
  `src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk`
- 需要调试包时加 `--debug`(输出路径中 `release` 换为 `debug`)
- 上架 Google Play 需构建 AAB:`cargo tauri android build --aab`

**签名说明**:当前工程未配置发布签名,release 产物为未签名 APK,无法直接安装。正式分发前请生成 keystore,并在 `src-tauri/gen/android/app/build.gradle.kts` 中配置 `signingConfig`(或通过 `cargo tauri android init --apk` 的签名向导重新初始化)。调试包自带调试签名,可直接安装。

## 开发调试

```sh
# 桌面端开发模式(热重载前端)
cargo tauri dev

# Android 真机/模拟器调试(需已连接设备或启动模拟器)
cargo tauri android dev

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
```

## 推荐 IDE 配置

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## 工作原理

DOCX 本质是 ZIP 压缩包。工具解包后定位 `word/settings.xml`,移除其中的 `<w:documentProtection>` 元素(可选移除 `<w:trackRevisions>`),再用与原文档相同的压缩参数重新打包。除该文件外,其余条目(正文、样式、媒体等)的字节内容与元数据均原样保留,因此格式不会受损。
