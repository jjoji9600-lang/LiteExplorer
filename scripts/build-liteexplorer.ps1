# LiteExplorer 一键构建脚本（Windows）
# 自动探测本机 MSVC BuildTools 与 Windows 10 SDK，离线构建 release-fast 并修复 Medium 完整性级别。

param(
    [ValidateSet("dev", "release-fast", "release")]
    [string]$Profile = "release-fast",
    [switch]$Online
)

$ErrorActionPreference = "Stop"

# 自动探测最新 MSVC 与 Windows 10 SDK 版本
$vcBase = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC"
if (-not (Test-Path $vcBase)) {
    $vcBase = "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC"
}
if (-not (Test-Path $vcBase)) {
    throw "未找到 VS2022 MSVC BuildTools 目录。"
}
$msvcVer = (Get-ChildItem $vcBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
$msvc = Join-Path $vcBase $msvcVer

$sdk = "C:\Program Files (x86)\Windows Kits\10"
$sdkLibBase = Join-Path $sdk "Lib"
if (-not (Test-Path $sdkLibBase)) {
    throw "未找到 Windows Kits 10 SDK 目录。"
}
$sdkVer = (Get-ChildItem $sdkLibBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name

$rustBin = Join-Path $env:USERPROFILE ".rustup\toolchains\1.100.0-x86_64-pc-windows-msvc\bin"
$env:RUSTUP_TOOLCHAIN = "1.100.0-x86_64-pc-windows-msvc"
$env:PATH = "$msvc\bin\Hostx64\x64;$sdk\bin\$sdkVer\x64;$rustBin;$env:PATH"
$env:LIB = "$msvc\lib\x64;$sdk\Lib\$sdkVer\um\x64;$sdk\Lib\$sdkVer\ucrt\x64"
$env:INCLUDE = "$msvc\include;$sdk\Include\$sdkVer\ucrt;$sdk\Include\$sdkVer\um;$sdk\Include\$sdkVer\shared;$sdk\Include\$sdkVer\winrt"

$repoRoot = Split-Path -Parent $PSScriptRoot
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
    Write-Host "MSVC: $msvcVer | SDK: $sdkVer"
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build 失败，退出码：$LASTEXITCODE"
    }

    $outDir = if ($Profile -eq "dev") { "debug" } else { $Profile }
    $exePath = Join-Path $repoRoot "target\$outDir\liteexplorer.exe"
    if (-not (Test-Path $exePath)) {
        throw "未找到构建产物：$exePath"
    }

    # 设置 Medium 完整性级别，防止在受限环境中构建的 exe 双击被拦截
    icacls $exePath /setintegritylevel Medium | Out-Null
    $item = Get-Item $exePath
    $sizeMb = [Math]::Round($item.Length / 1MB, 2)
    Write-Host "构建完成：$exePath ($sizeMb MB)"
} finally {
    Pop-Location
}
