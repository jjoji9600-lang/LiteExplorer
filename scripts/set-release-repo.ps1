# LiteExplorer 发布仓库一键切换脚本（Windows）
# 同步更新以下 3 处仓库配置，严禁指向上游原版 Koimsurai/Arke：
# 1. release.toml 中的 repo
# 2. crates/app/src/build_info.rs 中的 SOURCE_URL
# 3. installer/arke.iss 中的 AppPublisherURL / AppSupportURL / AppUpdatesURL

param(
    [Parameter(Mandatory = $true)]
    [string]$Repo,
    [switch]$WhatIf
)

$ErrorActionPreference = "Stop"
$trimmed = $Repo.Trim()

# 校验 owner/repo 格式，防止误填 URL 或空白值
if ($trimmed -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') {
    throw "仓库名格式无效：$Repo（应为 GitHub owner/name，例如 myorg/LiteExplorer）"
}

# 强制拦截上游原版 Arke 仓库，防止自动更新覆盖 liteexplorer.exe
if ($trimmed.Equals("Koimsurai/Arke", [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "拒绝切换到上游原版仓库 Koimsurai/Arke，请提供 LiteExplorer 独立仓库（owner/name）。"
}

$repoRoot = Split-Path -Parent $PSScriptRoot
$repoUrl = "https://github.com/$trimmed"
$issuesUrl = "$repoUrl/issues"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# 定义 3 处需要同步替换的文件与规则
$targets = @(
    @{
        Path = Join-Path $repoRoot "release.toml"
        Label = "release.toml"
        Replace = {
            param([string]$text)
            $next = [regex]::Replace($text, '(?m)^repo\s*=\s*"[^"]*"', "repo = `"$trimmed`"")
            if ($next -eq $text -and $text -notmatch "(?m)^repo\s*=\s*`"$([regex]::Escape($trimmed))`"") {
                throw '未在 release.toml 中找到 repo = "..." 配置行。'
            }
            return $next
        }
    },
    @{
        Path = Join-Path $repoRoot "crates\app\src\build_info.rs"
        Label = "crates/app/src/build_info.rs"
        Replace = {
            param([string]$text)
            $next = [regex]::Replace(
                $text,
                '(?m)^(pub\(crate\)\s+const\s+SOURCE_URL:\s*&str\s*=\s*)"[^"]*";',
                "`$1`"$repoUrl`";"
            )
            if ($next -eq $text -and $text -notmatch [regex]::Escape("const SOURCE_URL: &str = `"$repoUrl`";")) {
                throw "未在 crates/app/src/build_info.rs 中找到 SOURCE_URL 常量。"
            }
            return $next
        }
    },
    @{
        Path = Join-Path $repoRoot "installer\arke.iss"
        Label = "installer/arke.iss"
        Replace = {
            param([string]$text)
            $next = [regex]::Replace($text, '(?m)^AppPublisherURL=.*$', "AppPublisherURL=$repoUrl")
            $next = [regex]::Replace($next, '(?m)^AppSupportURL=.*$', "AppSupportURL=$issuesUrl")
            $next = [regex]::Replace($next, '(?m)^AppUpdatesURL=.*$', "AppUpdatesURL=$repoUrl/releases")
            if ($next -notmatch [regex]::Escape("AppPublisherURL=$repoUrl")) {
                throw "未在 installer/arke.iss 中找到 AppPublisherURL 配置。"
            }
            return $next
        }
    }
)

foreach ($target in $targets) {
    if (-not (Test-Path $target.Path)) {
        throw "未找到目标文件：$($target.Label)"
    }
    $original = [System.IO.File]::ReadAllText($target.Path, [System.Text.Encoding]::UTF8)
    $updated = & $target.Replace $original
    if ($WhatIf) {
        if ($updated -eq $original) {
            Write-Host "[WhatIf] $($target.Label)：无变化（已是 $trimmed）"
        } else {
            Write-Host "[WhatIf] 将更新 $($target.Label) -> $repoUrl"
        }
    } else {
        [System.IO.File]::WriteAllText($target.Path, $updated, $utf8NoBom)
        Write-Host "已更新：$($target.Label)"
    }
}

Write-Host ""
if ($WhatIf) {
    Write-Host "预览完成（-WhatIf 未写入任何文件）。"
} else {
    Write-Host "仓库已切换为 $trimmed。请继续："
    Write-Host "1. 检查并更新 README*.md 中的下载链接与截图说明。"
    Write-Host "2. 运行 pwsh -NoProfile -File scripts/setup-signing-key.ps1 生成并写入独立更新签名公钥。"
}
