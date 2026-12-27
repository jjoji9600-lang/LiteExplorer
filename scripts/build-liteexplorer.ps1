# LiteExplorer 一键构建脚本（Windows）
# 优先通过 vswhere.exe 自动探测 VS/BuildTools MSVC 与 Windows 10 SDK，
# 并从 rust-toolchain.toml 读取工具链版本，构建产物后修复 Medium 完整性级别。

param(
    [ValidateSet("dev", "release-fast", "release")]
    [string]$Profile = "release-fast",
    [switch]$Online
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot

# 优先使用 vswhere.exe 探测任意版本 Visual Studio / BuildTools 的 MSVC 工具链
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vcBase = $null
if (Test-Path $vswhere) {
    $vsInstall = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1
    if ($vsInstall) {
        $candidate = Join-Path $vsInstall "VC\Tools\MSVC"
        if (Test-Path $candidate) {
            $vcBase = $candidate
        }
    }
}
if (-not $vcBase) {
    foreach ($fallback in @(
        "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC",
        "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC",
        "C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Tools\MSVC",
        "C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Tools\MSVC"
    )) {
        if (Test-Path $fallback) {
            $vcBase = $fallback
            break
        }
    }
}
if (-not $vcBase) {
    throw "未找到 Visual Studio MSVC BuildTools 目录。"
}
$msvcVer = (Get-ChildItem $vcBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
$msvc = Join-Path $vcBase $msvcVer

$sdk = "C:\Program Files (x86)\Windows Kits\10"
$sdkLibBase = Join-Path $sdk "Lib"
if (-not (Test-Path $sdkLibBase)) {
    throw "未找到 Windows Kits 10 SDK 目录。"
}
$sdkVer = (Get-ChildItem $sdkLibBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name

# 从 rust-toolchain.toml 动态读取锁定版本，避免硬编码工具链号
$toolchainFile = Join-Path $repoRoot "rust-toolchain.toml"
$channel = $null
if (Test-Path $toolchainFile) {
    $channelLine = Get-Content $toolchainFile | Where-Object { $_ -match '^\s*channel\s*=\s*"([^"]+)"' } | Select-Object -First 1
    if ($channelLine -match 'channel\s*=\s*"([^"]+)"') {
        $channel = $Matches[1]
    }
}
if (-not $channel) {
    throw "无法从 rust-toolchain.toml 解析 channel 版本。"
}
$toolchain = "$channel-x86_64-pc-windows-msvc"
$rustBin = Join-Path $env:USERPROFILE ".rustup\toolchains\$toolchain\bin"
if (-not (Test-Path $rustBin)) {
    # 兼容未带目标三元组后缀的 rustup 安装目录
    $altBin = Join-Path $env:USERPROFILE ".rustup\toolchains\$channel\bin"
    if (Test-Path $altBin) {
        $rustBin = $altBin
    }
}

$env:RUSTUP_TOOLCHAIN = $toolchain
$env:PATH = "$msvc\bin\Hostx64\x64;$sdk\bin\$sdkVer\x64;$rustBin;$env:PATH"
$env:LIB = "$msvc\lib\x64;$sdk\Lib\$sdkVer\um\x64;$sdk\Lib\$sdkVer\ucrt\x64"
$env:INCLUDE = "$msvc\include;$sdk\Include\$sdkVer\ucrt;$sdk\Include\$sdkVer\um;$sdk\Include\$sdkVer\shared;$sdk\Include\$sdkVer\winrt"

Push-Location $repoRoot
try {
    $cargoArgs = @("build", "--bin", "liteexplorer")
    if (-not $Online) {
        $cargoArgs += "--offline"
    }
    if ($Profile -ne "dev") {
        $cargoArgs += @("--profile", $Profile)
    }
    Write-Host "正在构建 LiteExplorer ($Profile)..."
    Write-Host "Toolchain: $toolchain | MSVC: $msvcVer | SDK: $sdkVer"
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build 失败，退出码：$LASTEXITCODE"
    }

    $outDir = if ($Profile -eq "dev") { "debug" } else { $Profile }
    $exePath = Join-Path $repoRoot "target\$outDir\liteexplorer.exe"
    if (-not (Test-Path $exePath)) {
        throw "未找到构建产物：$exePath"
    }

    # 设置 Medium 完整性级别，防止在受限环境中构建的 exe 双击被拦截；
    # 低完整性进程调用 icacls 提级时可能返回退出码 0 却未实际生效，因此必须回读校验。
    $icaclsOutput = & icacls $exePath /setintegritylevel Medium 2>&1
    $icaclsExit = $LASTEXITCODE
    $aclCheck = (& icacls $exePath 2>&1) -join "`n"
    if ($icaclsExit -ne 0 -or $aclCheck -match 'Low Mandatory Level') {
        Write-Warning "未能将完整性级别提升为 Medium（当前仍为 Low 或执行失败），双击 exe 将触发 Windows 安全警告。"
        Write-Warning "请在普通 PowerShell 终端手动执行：icacls `"$exePath`" /setintegritylevel Medium"
        if ($icaclsExit -ne 0 -and $icaclsOutput) {
            Write-Warning ("icacls 输出：" + ($icaclsOutput -join " "))
        }
    }
    $item = Get-Item $exePath
    $sizeMb = [Math]::Round($item.Length / 1MB, 2)
    Write-Host "构建完成：$exePath ($sizeMb MB)"
} finally {
    Pop-Location
}
