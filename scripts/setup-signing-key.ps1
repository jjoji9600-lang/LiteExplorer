# LiteExplorer 独立自动更新签名密钥生成脚本（Windows）
# 复用 cargo xtask keygen 生成 minisign 公私钥对：
# - 私钥仅写入仓库外部目录（默认 %USERPROFILE%\.liteexplorer-keys\），绝不入仓也不回显内容；
# - 公钥默认写入 crates/app/src/update_sig.rs 的 KEYS 数组。

param(
    [string]$OutDir = (Join-Path $env:USERPROFILE ".liteexplorer-keys"),
    [switch]$Force,
    [switch]$NoApply
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot

# 优先使用 vswhere.exe 探测 MSVC 与 Windows 10 SDK，确保离线编译 xtask 可用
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
if ($vcBase) {
    $msvcVer = (Get-ChildItem $vcBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
    $msvc = Join-Path $vcBase $msvcVer
    $sdk = "C:\Program Files (x86)\Windows Kits\10"
    $sdkLibBase = Join-Path $sdk "Lib"
    if (Test-Path $sdkLibBase) {
        $sdkVer = (Get-ChildItem $sdkLibBase -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
        $env:PATH = "$msvc\bin\Hostx64\x64;$sdk\bin\$sdkVer\x64;$env:PATH"
        $env:LIB = "$msvc\lib\x64;$sdk\Lib\$sdkVer\um\x64;$sdk\Lib\$sdkVer\ucrt\x64"
        $env:INCLUDE = "$msvc\include;$sdk\Include\$sdkVer\ucrt;$sdk\Include\$sdkVer\um;$sdk\Include\$sdkVer\shared;$sdk\Include\$sdkVer\winrt"
    }
}

# 从 rust-toolchain.toml 读取锁定工具链版本
$toolchainFile = Join-Path $repoRoot "rust-toolchain.toml"
if (Test-Path $toolchainFile) {
    $channelLine = Get-Content $toolchainFile | Where-Object { $_ -match '^\s*channel\s*=\s*"([^"]+)"' } | Select-Object -First 1
    if ($channelLine -match 'channel\s*=\s*"([^"]+)"') {
        $channel = $Matches[1]
        $toolchain = "$channel-x86_64-pc-windows-msvc"
        $rustBin = Join-Path $env:USERPROFILE ".rustup\toolchains\$toolchain\bin"
        if (-not (Test-Path $rustBin)) {
            $rustBin = Join-Path $env:USERPROFILE ".rustup\toolchains\$channel\bin"
        }
        $env:RUSTUP_TOOLCHAIN = $toolchain
        if (Test-Path $rustBin) {
            $env:PATH = "$rustBin;$env:PATH"
        }
    }
}

# 使用仓库内独立临时目录，避免受限环境默认 TEMP 权限问题
$env:TEMP = $env:TMP = Join-Path $repoRoot "target\test-tmp"
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null

$xtaskArgs = @("run", "-p", "xtask", "--offline", "--", "keygen", "--out", $OutDir)
if (-not $NoApply) {
    $xtaskArgs += "--apply"
}
if ($Force) {
    $xtaskArgs += "--force"
}

Push-Location $repoRoot
try {
    Write-Host "正在仓库外目录生成 LiteExplorer 自动更新签名密钥对：$OutDir"
    & cargo @xtaskArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo xtask keygen 失败，退出码：$LASTEXITCODE"
    }
    Write-Host ""
    Write-Host "下一步操作提示："
    Write-Host "1. 请妥善备份私钥文件 liteexplorer-update.key（严禁提交到 Git 仓库）。"
    Write-Host "2. 将 liteexplorer-update.key 的文件内容配置到 GitHub Actions Secret：MINISIGN_SECRET_KEY。"
    Write-Host "3. 设置环境变量后可运行 'cargo xtask sign-check --offline' 验证公私钥匹配。"
} finally {
    Pop-Location
}
