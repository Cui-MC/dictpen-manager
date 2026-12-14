# 有道词典笔管理器（dictpen-manager）

用 Rust 写的有道词典笔管理器（图形界面 + 命令行），通过 `adb` 直连设备，管理词笔里的第三方小程序（`.amr`）、浏览文件/截图/日志、查看设备状态、执行系统操作。

> 目标机型：有道词典笔（Rockchip RK3562 / Buildroot，Linux 5.10，aarch64；例如 "YoudaoDictionaryPen-<编号>"、"Nexus 4" 伪装机型）。

## 功能

### 图形界面（不带参数启动 `dictpen.exe`）

| 页面 | 功能 |
| --- | --- |
| 设备 | 列出/刷新设备、TCP 连接（IP:端口）、重启、关机、切换页面（1\~7） |
| 系统 | 亮度滑杆（0\~255）、音量滑杆、注入按键（KEY_BACK/HOME/VOLUMEUP…）、截屏、重启 adb |
| 小程序 | 安装 `.amr`、卸载、启动到指定页面、刷新列表（扫描 `miniapp_cli` 安装目录） |
| 文件 | 浏览 `/userdisk`、`/userdata`、`/tmp`、`/oem` 等目录，下载/上传/删除/预览文本 |
| 截图 | 截取当前屏幕（`miniapp_cli capture`），保存 PNG |
| 日志 | 列出 `/userdata/applog` 日志，查看内容、过滤关键字、保存 |
| 终端 | 高级 shell（复合命令需先解锁，见下） |

### 命令行（带参数启动）

```text
dictpen.exe devices                     # 列出设备
dictpen.exe info                        # 设备信息（系统/板卡/内存/电量/亮度/存储/WiFi/shell 解锁状态）
dictpen.exe apps                        # 已安装小程序（appid + 安装时间）
dictpen.exe files [目录] [serial]       # 列目录（默认 /userdisk）
dictpen.exe install <xxx.amr> [serial]  # 安装小程序（推送到设备后 miniapp_cli install）
dictpen.exe uninstall <appid>           # 卸载
dictpen.exe start <appid> [page] [serial] # 启动小程序到指定页面（如 poem）
dictpen.exe screenshot <out.png>        # 截屏保存
dictpen.exe logs [list|read <文件>]     # 查看日志
dictpen.exe shell "<命令>"              # 执行设备 shell 命令
dictpen.exe capture                     # miniapp_cli capture 截帧到设备 /tmp
dictpen.exe unlock                      # 解锁设备高级 shell
```

### 设备说明（已在实机验证）

- 设备系统为 Buildroot（不是 Android）：没有 `getprop/logcat/screencap`，截屏走 `miniapp_cli capture <path>`。
- `adb shell` 已有 root，但执行含 `;`、`|`、重定向等复合命令前会要求认证：
  `/usr/bin/adbd_auth.sh` 校验密码后 `touch /tmp/.adb_auth_verified`。
  本工具的"解锁高级 shell"等同于在 root 下创建该文件；之后复合命令可直接执行。
- `miniapp_cli` 支持：`memoryApp / trimImageCache / debugApp / debugService / memoryUsage / memoryUsageGC /
  dumpMemory / install / uninstall / start / startService / capture / captureFB / beginMonkey / stopMonkey / injectKey / setRenderConfig`
  （没有 wiki 里写的一部分命令，本工具以 `adb shell miniapp_cli` 输出为准）。
- 常用设备路径：小程序数据 `/userdisk/miniapp/{cache,config,data,downloaded,recovery}`、
  应用数据 `/userdata/miniapp/data/mini_app/pkg/<appid>/data`、日志 `/userdata/applog/`、配置 `/userdata/cfg/`、
  用户数据 `/userdata/DictPenData/`、OEM `/oem/YoudaoDictPen/output`。

## 依赖

- Windows 10/11 x64（已用 WinLibs MinGW 构建）
- `adb`（Android platform-tools，`adb` 在 PATH 或同目录，或设置环境变量 `ADB_PATH`）
- 设备已开启 adb 调试且已授权（`adb devices` 能看到设备）

## 构建

项目路径含中文时 MinGW 的 `ld` 无法读取路径，**必须复制到纯 ASCII 路径构建**（例如 `C:\dictpen`）。

```powershell
# 1. 安装 Rust（gnu 目标）与 MinGW
winget install Rustlang.Rustup
rustup default stable-x86_64-pc-windows-gnu
winget install --id BrechtSanders.WinLibs.POSIX.UCRT -e

# 2. 复制源码到 ASCII 路径
robocopy <本项目目录> C:\dictpen /E

# 3. 指定链接器（.cargo/config.toml）
# [target.x86_64-pc-windows-gnu]
# linker = "C:\\Users\\<你>\\AppData\\Local\\Microsoft\\WinGet\\Packages\\BrechtSanders.WinLibs.POSIX.UCRT_*\\mingw64\\bin\\x86_64-w64-mingw32-gcc.exe"

# 4. 构建
cd C:\dictpen
$env:PATH = "C:\dictpen\_tools\cargo\bin;<mingw64>\bin;" + $env:PATH
cargo build --release
```

产物：`target\release\dictpen.exe`。双击启动的是 GUI（无控制台窗口）；带参数运行走 CLI。

## 目录结构

```
src/
  main.rs      入口：无参数 → GUI；有参数 → CLI
  app.rs       egui 应用状态与页面调度
  adb.rs       adb 封装（超时、push/pull、exec-out、解锁、shell 包装）
  model.rs     设备信息采集、目录解析、小程序列表、路径常量
  config.rs    配置与小程序记录（dictpen.json / apps.json）
  cli.rs       命令行子命令
  ui/          8 个页面：设备/系统/小程序/文件/截图/日志/终端/设置
```

## 已知限制

- 小程序没有"列名字"的 API：未记录的 appid 在列表里显示为 `—`；安装时可填写名称并记录到 `apps.json`。
- `miniapp_cli` 没有 backup 等命令，管理器按 `miniapp/data/mini_app/pkg` 目录识别已安装应用。
- 复合 shell 命令需要先解锁（未重启时 `dictpen.exe unlock` 即可；设备重启后 /tmp 清空，需 `dictpen.exe unlock <密码>` 或界面上的“解锁 shell”密码框）。
- 文件删除/卸载等操作会先弹确认框，但请自行确认设备数据备份。


