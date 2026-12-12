# DOCX 解锁工具

移除 Word 文档「限制编辑」保护的本地工具,支持 Windows、macOS、Linux 桌面版与 Android 版。

## 功能

- **解除限制编辑**:移除 `word/settings.xml` 中的 `documentProtection` 元素,正文与格式保持不变
- **关闭修订跟踪**:可选同时移除 `trackRevisions` 开关
- **仅检测模式**:只检查文档是否存在保护设置,不改动文件
- **批量处理**:支持多选与拖放,逐个报告处理结果
- **导出解锁副本**:桌面和 Android 每批选择一次输出文件夹。需要修改的文档各导出一份 DOCX，未改动的文档会跳过。重名时自动编号，单份失败后继续处理其余文档，原件始终保留。
- **完全本地**:所有处理在本机完成,不上传任何数据

> 注意:本工具只解除「限制编辑」,**不支持**破解文档打开密码。

## 技术栈

- [Tauri 2](https://tauri.app/)(Rust 后端 + 系统 WebView 前端)
- 前端为纯 HTML/CSS/JavaScript,无 npm 依赖、无需构建步骤
- 通过 `zip` 生成 DOCX 副本，仅修改 `word/settings.xml`，其余 ZIP 条目的压缩数据直接复制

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

本仓库已生成 `src-tauri/gen/android/`(应用 ID `unicom.studio.docx.unprotect`,minSdk 24),无需再执行。若删除重建:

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

**签名说明**：未配置签名环境变量的本地 Release APK 为未签名包。调试包带调试签名。GitHub Release 通过仓库 Secrets 配置正式签名，见下节。

## 自动发布 GitHub Release

[`.github/workflows/release.yml`](.github/workflows/release.yml) 由 `vMAJOR.MINOR.PATCH` 标签触发。标签须与 `src-tauri/tauri.conf.json` 的 `version` 一致。Windows 和 Android 均构建成功后，工作流会创建 Release 草稿、上传并发布以下文件：

- Windows x64 Portable ZIP。解压后运行 `docx-unprotect.exe`，目标电脑需要 Microsoft Edge WebView2 Runtime。
- Windows x64 NSIS 安装包（`-setup.exe`）。
- 四份正式签名的 Android APK（`arm64-v8a`、`armeabi-v7a`、`x86`、`x86_64`）。大多数较新的 Android 手机选择 `arm64-v8a`。
- `SHA256SUMS.txt`，包含以上六份产物的 SHA-256。

### 配置 Android 正式签名

在仓库的 **Settings → Secrets and variables → Actions** 添加以下 Repository secrets。已有正式签名 keystore 时沿用该文件；首次从新应用 ID 发布时，妥善保存原始 keystore，后续版本继续使用同一把密钥。

| Secret | 内容 |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | JKS 或 PKCS12 keystore 文件的 Base64 内容 |
| `ANDROID_KEYSTORE_PASSWORD` | keystore 密码 |
| `ANDROID_KEY_ALIAS` | 签名密钥的别名 |
| `ANDROID_KEY_PASSWORD` | 签名密钥密码 |

已安装并登录 GitHub CLI 时，可以直接从文件设置 Base64 secret。此命令不会把 Base64 内容输出到终端：

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path '.\android-release.jks').Path)) |
  gh secret set ANDROID_KEYSTORE_BASE64
```

其余三个值在仓库设置中填写，也可分别运行 `gh secret set SECRET_NAME` 后按提示输入。工作流会验证 APK 签名、应用 ID、版本和 ABI。缺少任何签名 secret 时，发布会停止。

### 推送版本标签

先提交并推送包含 workflow、目标版本和全部源代码的提交，再为该提交打标签。以版本 `0.1.0` 为例：

```sh
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

Android 应用 ID 为 `unicom.studio.docx.unprotect`。Android 将旧应用 ID 的安装视为独立应用。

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

DOCX 是 ZIP 压缩包。工具检测 `word/settings.xml` 中已启用的编辑限制，可选关闭修订跟踪，然后把需要修改的文档导出为解锁副本。正文、样式、媒体等条目的内容随副本保留。仅检测无需选择输出文件夹。
