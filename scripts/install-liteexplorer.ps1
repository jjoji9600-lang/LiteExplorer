# LiteExplorer 一键安装/更新部署脚本（Windows）
# 用途：将构建产物复制到固定用户目录（默认 %LOCALAPPDATA%\Programs\LiteExplorer），
# 自动修复 Medium 完整性级别，可选一键开启替代 Windows 文件资源管理器设置并启动应用。

param(
    [ValidateSet("dev", "release-fast", "release")]
    [string]$Profile = "release-fast",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\LiteExplorer"),
    [switch]$EnableTakeover,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
$outDir = if ($Profile -eq "dev") { "debug" } else { $Profile }
$srcExe = Join-Path $repoRoot "target\$outDir\liteexplorer.exe"
$dstExe = Join-Path $InstallDir "liteexplorer.exe"
$roamingDir = Join-Path $env:APPDATA "LiteExplorer"
$settingsPath = Join-Path $roamingDir "settings.json"

# 1. 确认构建产物存在
if (-not (Test-Path -LiteralPath $srcExe)) {
    throw "未找到构建产物：$srcExe。请先运行 scripts/build-liteexplorer.ps1 -Profile $Profile。"
}

# 2. 温和关闭正在运行的旧 liteexplorer 进程（仅限 liteexplorer，不影响其他进程）
$running = Get-Process -Name "liteexplorer" -ErrorAction SilentlyContinue
if ($running) {
    Write-Host "检测到正在运行的 liteexplorer 进程，正在请求退出..."
    foreach ($proc in $running) {
        try {
            [void]$proc.CloseMainWindow()
        } catch {
            # 忽略无主窗口的后台托盘进程
        }
    }
    $deadline = (Get-Date).AddSeconds(3)
    while ((Get-Date) -lt $deadline) {
        if (-not (Get-Process -Name "liteexplorer" -ErrorAction SilentlyContinue)) {
            break
        }
        Start-Sleep -Milliseconds 200
    }
    $stillRunning = Get-Process -Name "liteexplorer" -ErrorAction SilentlyContinue
    if ($stillRunning) {
        Write-Host "进程仍在后台常驻，正在结束旧 liteexplorer 进程..."
        $stillRunning | Stop-Process -Force
        $deadline = (Get-Date).AddSeconds(3)
        while ((Get-Date) -lt $deadline) {
            if (-not (Get-Process -Name "liteexplorer" -ErrorAction SilentlyContinue)) {
                break
            }
            Start-Sleep -Milliseconds 200
        }
    }
}

# 3. 复制 exe 到目标目录，并检查便携模式标记
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -LiteralPath $srcExe -Destination $dstExe -Force

foreach ($marker in @("portable", "portable.txt", "data")) {
    $markerPath = Join-Path $InstallDir $marker
    if (Test-Path -LiteralPath $markerPath) {
        Write-Warning "安装目录存在便携模式标记 ($markerPath)，系统接管开关将在便携模式下被禁用。"
    }
}

# 4. 校验并修复完整性级别（避免低完整性标签触发 Windows 安全警告）
$aclBefore = (& icacls $dstExe 2>&1) -join "`n"
if ($aclBefore -match "Low Mandatory Level") {
    Write-Host "检测到 Low Mandatory Level，正在提升为 Medium..."
    $icaclsOutput = & icacls $dstExe /setintegritylevel Medium 2>&1
    $icaclsExit = $LASTEXITCODE
    $aclAfter = (& icacls $dstExe 2>&1) -join "`n"
    if ($icaclsExit -ne 0 -or $aclAfter -match "Low Mandatory Level") {
        Write-Warning "未能将完整性级别提升为 Medium（退出码：$icaclsExit）。"
        Write-Warning "请在普通 PowerShell 终端手动执行：icacls `"$dstExe`" /setintegritylevel Medium"
        if ($icaclsOutput) {
            Write-Warning ("icacls 输出：" + ($icaclsOutput -join " "))
        }
    }
}

# 5. 可选：显式传入 -EnableTakeover 时备份并更新 settings.json 开启替代开关
if ($EnableTakeover) {
    New-Item -ItemType Directory -Force -Path $roamingDir | Out-Null
    if (Test-Path -LiteralPath $settingsPath) {
        $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
        $backupPath = "$settingsPath.bak-$stamp"
        Copy-Item -LiteralPath $settingsPath -Destination $backupPath -Force
        Write-Host "已备份现有设置：$backupPath"

        $raw = Get-Content -LiteralPath $settingsPath -Raw -Encoding UTF8
        if ([string]::IsNullOrWhiteSpace($raw)) {
            throw "现有 settings.json 为空，已中止以免覆盖用户配置。"
        }
        $settings = $raw | ConvertFrom-Json -ErrorAction Stop
    } else {
        $settings = [PSCustomObject]@{}
    }

    foreach ($key in @(
        "keep_running",
        "open_folders_in_arke",
        "win_e_opens_arke",
        "autostart",
        "start_menu"
    )) {
        $settings | Add-Member -NotePropertyName $key -NotePropertyValue $true -Force
    }

    $json = $settings | ConvertTo-Json -Depth 20
    [System.IO.File]::WriteAllText($settingsPath, $json, [System.Text.UTF8Encoding]::new($false))
    Write-Host "已开启替代 Windows 文件资源管理器开关：$settingsPath"
}

$labelLines = (& icacls $dstExe 2>&1) | Select-String -Pattern "Mandatory Label"
Write-Host "已安装：$dstExe"
if ($labelLines) {
    Write-Host "完整性标签：$($labelLines -join ' | ')"
}

# 6. 默认启动新版 LiteExplorer
if (-not $NoLaunch) {
    $started = Start-Process -FilePath $dstExe -WorkingDirectory $InstallDir -PassThru
    Write-Host "已启动 LiteExplorer (PID: $($started.Id))"
}
