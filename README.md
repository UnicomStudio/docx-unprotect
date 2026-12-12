<img align="right" src="src-tauri/icons/128x128.png" width="128" height="128" alt="DOCX 解锁工具图标" />

[![DOCX Unlock](https://readme-typing-svg.demolab.com?font=Pixelify+Sans&size=44&pause=1300&color=2F9D75&vCenter=true&repeat=false&width=400&height=72&lines=DOCX+Unlock)](https://github.com/UnicomStudio/docx-unprotect)

---

> 在本机移除 Word 文档的「限制编辑」保护，批量生成可编辑副本，保留原件。

<a name="下载安装"></a>

## 📦 下载与安装

发布后，在 [GitHub Releases](https://github.com/UnicomStudio/docx-unprotect/releases) 的 **Assets** 中选择对应文件。

| 设备 | 选择 | 怎么运行 |
| --- | --- | --- |
| Windows x64 · 免安装 | `*-windows-x64-portable.zip` | 解压后运行 `DOCX 解锁工具.exe`，电脑需有 Microsoft Edge WebView2 Runtime。 |
| Windows x64 · 安装版 | `*-windows-x64-setup.exe` | 双击安装包并按提示安装。 |
| Android 7.0 及以上 | `*-android-<ABI>.apk` | 大多数手机选 `arm64-v8a`，其他设备按实际架构选择 `armeabi-v7a`、`x86` 或 `x86_64`。 |
| macOS | [从源码构建](#桌面版构建) | 按下方 macOS 说明构建。 |
| Linux x64 · Debian / Ubuntu | `*-linux-x64.deb` | 用发行版的包管理器安装。 |
| Linux x64 · RPM 发行版 | `*-linux-x64.rpm` | 用发行版的包管理器安装。 |
| Linux x64 · 免安装 | `*-linux-x64.AppImage` | 添加执行权限后运行。 |

Linux 发行包在 GitHub 的 `ubuntu-latest` 镜像上构建，较旧系统可能需要从源码构建。发行附件里的 `SHA256SUMS.txt` 可用于核对下载文件。

<a name="快速使用"></a>

## ⚡ 快速使用

1. 点击「添加文件」选择一个或多个 `.doc` 或 `.docx`。桌面端也可把文件拖到队列。
2. 只想查看是否有限制时，点击「仅检测」。需要关闭修订跟踪时，勾选对应选项。
3. 点击「生成解锁副本」，为本批选择一个输出文件夹。处理结果会逐项显示在队列中。

副本保留原格式。旧版 DOC 支持 Word 97 及之后的二进制格式。带打开密码的文件需先解密；带写入保留密码的 DOC 需先在 Word 中解除该设置。

## ✨ 功能

- **仅检测**：查看文档是否启用了编辑限制，跳过写入。
- **批量导出**：需要修改的文档生成副本，原件保留。重名自动编号，单份失败后继续处理其余文件。
- **关闭修订跟踪**：可选在副本中关闭跟踪，正文和样式随副本保留。
- **完全本地**：文档处理在本机完成。

<a name="从源码构建"></a>

## 🛠️ 从源码构建

安装 [Rust](https://rustup.rs/) 稳定版和 [Node.js](https://nodejs.org/) 22.12 或更新版本（推荐 Node.js 26 LTS）以及 [pnpm](https://pnpm.io/installation)，并在项目根目录运行：

```sh
cargo install tauri-cli --locked
pnpm install --frozen-lockfile
```

[桌面版构建](#桌面版构建) · [Android 版构建](#android-版构建)

<a name="桌面版构建"></a>

### 🖥️ 桌面版构建

#### Windows

1. 安装 [Visual Studio Build Tools](https://visualstudio.microsoft.com/zh-hans/visual-cpp-build-tools/),勾选「使用 C++ 的桌面开发」工作负载(MSVC + Windows SDK)
2. WebView2 Runtime:Windows 10/11 通常已自带,无需额外安装
3. 构建:

   ```sh
   cargo tauri build
   ```

   安装包位于 `src-tauri/target/release/bundle/`。仅构建免安装 EXE 时运行 `cargo tauri build --no-bundle`。

#### macOS

1. 安装 Xcode Command Line Tools:`xcode-select --install`
2. 构建:`cargo tauri build`
   产物:`src-tauri/target/release/bundle/dmg/` 与 `macos/`。

#### Linux

1. 安装 WebKitGTK 与相关依赖(Debian/Ubuntu 示例):

   ```sh
   sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
     libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
   ```

   其他发行版依赖见 [Tauri 官方文档](https://tauri.app/start/prerequisites/)。
2. 构建:`cargo tauri build`
   产物:`src-tauri/target/release/bundle/deb/`、`appimage/`、`rpm/`。

<a name="android-版构建"></a>

### 📱 Android 版构建

#### 1. 安装 Android 工具链

- [Android Studio](https://developer.android.com/studio)，使用 SDK Manager 安装项目所需组件。
- 通过 SDK Manager 安装:
  - SDK Platform(API 37)与 Build-Tools
  - NDK
  - Platform-Tools(用于 `adb` 调试)
- 配置环境变量(Windows 示例,默认安装路径):

  ```powershell
  $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
  $env:NDK_HOME = "$env:ANDROID_HOME\ndk\<版本号>"
  ```

  Linux/macOS 在 shell 配置中 export 对应路径。

#### 2. 安装 Rust Android 编译目标

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
```

#### 3. 初始化 Android 工程(仅首次)

本仓库已生成 `src-tauri/gen/android/`(应用 ID `unicom.studio.docx.unprotect`,minSdk 24),无需再执行。若删除重建:

```sh
cargo tauri android init
```

#### 4. 构建 APK

```sh
cargo tauri android build
```

- 产物为通用 APK(含 4 种 ABI),位于:
  `src-tauri/gen/android/app/build/outputs/apk/universal/release/` 下。
- 需要调试包时加 `--debug`(输出路径中 `release` 换为 `debug`)
- 上架 Google Play 需构建 AAB:`cargo tauri android build --aab`

**签名说明**：未配置签名环境变量的本地 Release APK 为未签名包。调试包带调试签名。GitHub Release 通过仓库 Secrets 配置正式签名，见下节。

## 🛠️ 开发调试

```sh
# 桌面端开发模式(热重载前端)
cargo tauri dev

# Android 真机/模拟器调试(需已连接设备或启动模拟器)
cargo tauri android dev

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml
```

### 推荐 IDE 配置

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## 🚀 自动发布 GitHub Release

[发布工作流](.github/workflows/release.yml) 在推送 `main` 时构建各平台，预热 pnpm、Rust、Tauri CLI 和 Gradle 缓存。Linux 在 `main` 上只编译，缓存按实际 Ubuntu 版本区分。推送版本标签后，所有构建通过才会统一发布 Windows x64 免安装包和安装包、Android 四个正式签名 APK、Linux x64 三种包和 `SHA256SUMS.txt`。

Release 正文自动汇总上一个可追溯的正式版本标签到本版之间的提交标题和短 SHA。首次发布会汇总当前标签可达的提交。

### 配置 Android 正式签名

在仓库的 **Settings → Secrets and variables → Actions** 添加以下 Repository secrets。已有正式签名 keystore 时沿用该文件；首次从新应用 ID 发布时，妥善保存原始 keystore，后续版本继续使用同一把密钥。

| Secret | 内容 |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | JKS 或 PKCS12 keystore 文件的 Base64 内容 |
| `ANDROID_KEYSTORE_PASSWORD` | keystore 密码 |
| `ANDROID_KEY_ALIAS` | 签名密钥的别名 |
| `ANDROID_KEY_PASSWORD` | 签名密钥密码 |

已安装 Python 和 GitHub CLI 并登录时，可将 PKCS12 密钥库编码后直接交给 `gh`。命令不会把密钥内容打印到终端。

```powershell
python -c "import base64,pathlib,subprocess; data=base64.b64encode(pathlib.Path('android-release.p12').read_bytes()); subprocess.run(['gh','secret','set','ANDROID_KEYSTORE_BASE64','--repo','UnicomStudio/docx-unprotect'],input=data,check=True)"
```

其余三个值在仓库设置中填写，也可分别运行 `gh secret set SECRET_NAME --repo UnicomStudio/docx-unprotect` 后按提示输入。工作流会验证 APK 签名、应用 ID、版本和 ABI。缺少任何签名 secret 时，发布会停止。

### 推送版本标签

先将目标版本写入 `src-tauri/tauri.conf.json`，提交并推送代码。等 `main` 构建完成后，为该提交打上与版本一致的新标签。以 `0.1.0` 为例：

```sh
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

Android 应用 ID 为 `unicom.studio.docx.unprotect`。

## 🔍 技术栈与工作原理

- [Tauri 2](https://tauri.app/)(Rust 后端 + 系统 WebView 前端)
- 前端使用 [Vue 3](https://vuejs.org/)，由 [Vite](https://vite.dev/) 构建。运行 Tauri 开发或打包命令时，会自动启动 Vite 或生成 `dist/`。
- 通过 `zip` 生成 DOCX 副本，仅修改 `word/settings.xml`，其余 ZIP 条目的压缩数据直接复制

旧版 DOC 使用复合二进制文件格式。工具通过 Rust 的 `cfb` 库只修改文档级保护和修订跟踪设置，保留已有修订、正文和排版数据。

DOCX 是 ZIP 压缩包。工具检测 `word/settings.xml` 中已启用的编辑限制，可选关闭修订跟踪，然后把需要修改的文档导出为解锁副本。正文、样式、媒体等条目的内容随副本保留。仅检测无需选择输出文件夹。
