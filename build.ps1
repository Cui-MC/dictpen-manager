# build.ps1 —— 在纯 ASCII 路径构建字典笔管理器
#
# 说明：项目若位于含中文的路径，MinGW 的 ld 无法读取目标文件名，会报
#   "cannot open output file ... Non-UTF-8 output"
# 因此构建时把源码复制到 ASCII 路径（默认 C:\dictpen），再从那里 cargo build。
#
# 用法：
#   powershell -ExecutionPolicy Bypass -File build.ps1
#   powershell -ExecutionPolicy Bypass -File build.ps1 -WorkDir D:\dictpen
param(
  [string]$WorkDir = "C:\dictpen"
)

$ErrorActionPreference = "Stop"
$src = $PSScriptRoot
# 从 WinGet 包目录自动定位 WinLibs（避免写死用户名）
$mingwBin = $null
$pkgRoot = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
if (Test-Path $pkgRoot) {
  $pkg = Get-ChildItem $pkgRoot -Directory -Filter "BrechtSanders.WinLibs.POSIX.UCRT_*" -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($pkg) {
    $cand = Join-Path $pkg.FullName "mingw64\bin"
    if (Test-Path (Join-Path $cand "x86_64-w64-mingw32-gcc.exe")) { $mingwBin = $cand }
  }
}
if (-not $mingwBin) { $mingwBin = "C:\Users\Public\WinLibs\mingw64\bin" }

if (-not (Test-Path "$mingwBin\x86_64-w64-mingw32-gcc.exe")) {
  throw "找不到 WinLibs MinGW：$mingwBin`n请先执行：winget install --id BrechtSanders.WinLibs.POSIX.UCRT -e"
}

# 系统若设置了 CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER（如 w64devkit），会覆盖 .cargo/config.toml
# 并导致 ld 报 "cannot find -lgcc_eh"；这里强制指向 WinLibs。
Remove-Item Env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER -ErrorAction SilentlyContinue
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$mingwBin\x86_64-w64-mingw32-gcc.exe"
Write-Host "==> linker = $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER"

New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
New-Item -ItemType Directory -Force -Path "$WorkDir\tmp" | Out-Null

Write-Host "==> 同步源码到 $WorkDir"
robocopy $src $WorkDir /E /XD target dist _ref .git node_modules _tools tmp /XF *.log *.png /NFL /NDL /NJH /NJS /R:1 /W:1 | Out-Null

# .cargo/config.toml：指定 WinLibs 的 gcc 作为链接器
New-Item -ItemType Directory -Force -Path "$WorkDir\.cargo" | Out-Null
@"
[target.x86_64-pc-windows-gnu]
linker = "$($mingwBin -replace '\\','\\')\\x86_64-w64-mingw32-gcc.exe"
"@ | Set-Content -Path "$WorkDir\.cargo\config.toml" -Encoding ASCII

Write-Host "==> 构建 release"
Push-Location $WorkDir
try {
  # 选择 rustup/cargo 目录：优先 WorkDir\_tools（本机预置），否则用用户默认安装
  if (-not $env:RUSTUP_HOME) {
    if (Test-Path "$WorkDir\_tools\rustup\toolchains") { $env:RUSTUP_HOME = "$WorkDir\_tools\rustup" }
    elseif (Test-Path "$env:USERPROFILE\.rustup") { $env:RUSTUP_HOME = "$env:USERPROFILE\.rustup" }
  }
  if (-not $env:CARGO_HOME) {
    if (Test-Path "$WorkDir\_tools\cargo") { $env:CARGO_HOME = "$WorkDir\_tools\cargo" }
    elseif (Test-Path "$env:USERPROFILE\.cargo") { $env:CARGO_HOME = "$env:USERPROFILE\.cargo" }
  }
  $rustc = "$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-gnu\bin\rustc.exe"
  if (Test-Path $rustc) { $env:RUSTC = $rustc }
  $env:TMP = "$WorkDir\tmp"
  $env:TEMP = "$WorkDir\tmp"
  $env:PATH = "$env:CARGO_HOME\bin;$mingwBin;$env:PATH"

  cargo build --release
  if ($LASTEXITCODE -ne 0) { throw "cargo build 失败" }

  $exe = "$WorkDir\target\release\dictpen.exe"
  New-Item -ItemType Directory -Force -Path "$src\dist" | Out-Null
  Copy-Item $exe "$src\dist\dictpen.exe" -Force
  Write-Host "==> 完成：$src\dist\dictpen.exe ($((Get-Item $exe).Length) 字节)"
}
finally {
  Pop-Location
}
