# 发版脚本：Cargo.toml 版本自增 → 提交 → 打 v* 标签 → 推送。
# 推送标签会触发 .github/workflows/release.yml 构建安装包并发布 GitHub Release。
# 用法：
#   .\release.ps1                  # 补丁位 +1（0.1.10 → 0.1.11）
#   .\release.ps1 -Part minor      # 0.1.10 → 0.2.0
#   .\release.ps1 -Part major      # 0.1.10 → 1.0.0
#   .\release.ps1 -Version 0.2.0   # 直接指定版本（可带 -rc1 后缀）
#   .\release.ps1 -DryRun          # 只打印计划，不改文件、不提交、不推送

param(
    [ValidateSet('major', 'minor', 'patch')]
    [string]$Part = 'patch',

    # 直接指定版本号（1.2.3 或 1.2.3-rc1），指定后忽略 -Part。
    [string]$Version,

    [string]$Remote = 'origin',

    # 只打印将要执行的操作。
    [switch]$DryRun,

    # 工作区有未提交改动时仍然继续（默认拒绝，避免把未完成的改动排除在发版之外）。
    [switch]$AllowDirty
)

$ErrorActionPreference = 'Stop'

if ($PSVersionTable.PSVersion.Major -lt 7) {
    throw '请用 PowerShell 7（pwsh）运行：pwsh -File release.ps1'
}

$root = $PSScriptRoot
$manifestPath = Join-Path $root 'Cargo.toml'
$lockPath = Join-Path $root 'Cargo.lock'

function Write-Step {
    param([string]$Message)
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Invoke-Git {
    param([string[]]$GitArgs)
    & git @GitArgs
    if ($LASTEXITCODE -ne 0) {
        throw "git $($GitArgs -join ' ') 失败（exit $LASTEXITCODE）"
    }
}

# 版本号唯一来源是 Cargo.toml 的 [package] 段，与 release.yml 的校验逻辑保持一致。
function Get-PackageVersion {
    param([string]$Manifest)
    $package = [regex]::Match($Manifest, '(?ms)^\[package\]\s*(?<body>.*?)(?=^\[|\z)')
    if (-not $package.Success) {
        throw 'Cargo.toml 缺少 [package] 段'
    }
    $match = [regex]::Match($package.Groups['body'].Value, '(?m)^version\s*=\s*"(.+)"\s*$')
    if (-not $match.Success) {
        throw 'Cargo.toml 的 [package] 段缺少 version'
    }
    return $match.Groups[1].Value
}

$committed = $false
$tagged = $false

Push-Location $root
try {
    if (-not (Test-Path -LiteralPath $manifestPath)) {
        throw "找不到 $manifestPath"
    }
    Invoke-Git @('remote', 'get-url', $Remote) | Out-Null

    $branch = ((& git rev-parse --abbrev-ref HEAD) | Out-String).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw 'git rev-parse 失败'
    }
    if (-not $branch -or $branch -eq 'HEAD') {
        throw '当前处于 detached HEAD，无法发版'
    }

    $oldVersion = Get-PackageVersion (Get-Content -LiteralPath $manifestPath -Raw)

    if ($Version) {
        if ($Version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') {
            throw "版本号格式不对：$Version（期望 1.2.3 或 1.2.3-rc1）"
        }
        $newVersion = $Version
    }
    else {
        $core = ($oldVersion -split '-', 2)[0]
        $parts = $core.Split('.')
        if ($parts.Count -ne 3) {
            throw "Cargo.toml 的 version 不是 x.y.z 形式：$oldVersion"
        }
        $major = [int]$parts[0]
        $minor = [int]$parts[1]
        $patch = [int]$parts[2]
        switch ($Part) {
            'major' { $major++; $minor = 0; $patch = 0 }
            'minor' { $minor++; $patch = 0 }
            default { $patch++ }
        }
        $newVersion = "$major.$minor.$patch"
    }

    if ($newVersion -eq $oldVersion) {
        throw "新版本与当前版本相同：$oldVersion"
    }

    $tag = "v$newVersion"

    $changes = @(& git status --porcelain --untracked-files=no)
    if ($LASTEXITCODE -ne 0) {
        throw 'git status 失败'
    }
    $foreign = @($changes | Where-Object { $_ -and ($_ -notmatch '\sCargo\.(toml|lock)$') })
    if ($foreign.Count -gt 0) {
        $list = ($foreign | ForEach-Object { '  ' + $_ }) -join "`n"
        if (-not $AllowDirty) {
            throw "工作区有未提交的改动，先提交后再发版（或加 -AllowDirty 强制继续）：`n$list"
        }
        Write-Warning "工作区有未提交的改动，它们不会进入 $tag：`n$list"
    }

    # git tag --list 查不到标签时不输出任何内容，直接 .Trim() 会对 $null 报错。
    $existingTag = ((& git tag --list $tag) | Out-String).Trim()
    if ($existingTag) {
        throw "标签 $tag 已存在，先确认版本号或删除旧标签"
    }

    Write-Step "版本 $oldVersion -> $newVersion，标签 $tag，分支 $branch -> $Remote"

    if ($DryRun) {
        Write-Step "[dry-run] Cargo.toml：version = `"$oldVersion`" -> `"$newVersion`""
        if (Test-Path -LiteralPath $lockPath) {
            Write-Step "[dry-run] Cargo.lock：rust_shot $oldVersion -> $newVersion"
        }
        Write-Step "[dry-run] git add Cargo.toml Cargo.lock"
        Write-Step "[dry-run] git commit -m `"chore: 版本 $newVersion`""
        Write-Step "[dry-run] git tag -a $tag -m `"RustShot $newVersion`""
        Write-Step "[dry-run] git push --atomic $Remote $branch $tag"
        Write-Host ''
        Write-Host '仅演练，未做任何改动。' -ForegroundColor Yellow
        return
    }

    Write-Step "写入 Cargo.toml"
    $manifest = Get-Content -LiteralPath $manifestPath -Raw
    $package = [regex]::Match($manifest, '(?ms)^\[package\]\s*(?<body>.*?)(?=^\[|\z)')
    $body = $package.Groups['body']
    $versionLine = [regex]::new('(?m)^version\s*=\s*"[^"]+"')
    $newBody = $versionLine.Replace($body.Value, "version = `"$newVersion`"", 1)
    $newManifest = $manifest.Substring(0, $body.Index) + $newBody + $manifest.Substring($body.Index + $body.Length)
    Set-Content -LiteralPath $manifestPath -Value $newManifest -NoNewline -Encoding utf8

    $written = Get-PackageVersion (Get-Content -LiteralPath $manifestPath -Raw)
    if ($written -ne $newVersion) {
        throw "Cargo.toml 写入后校验失败：现在是 $written"
    }

    if (Test-Path -LiteralPath $lockPath) {
        Write-Step "写入 Cargo.lock"
        $lock = Get-Content -LiteralPath $lockPath -Raw
        $lockEntry = [regex]::new('(?m)(\[\[package\]\]\s*\r?\nname = "rust_shot"\s*\r?\nversion = ")[^"]+(")')
        if (-not $lockEntry.IsMatch($lock)) {
            throw 'Cargo.lock 里找不到 rust_shot 的版本记录'
        }
        # 替换串里的 $1 紧跟版本号会组成 "$10" 这种两位数，.NET 会当成第 10 组
        # （不存在）而原样输出，把整个 [[package]] 段写坏。用 ${1} / ${2} 明确分组。
        $lock = $lockEntry.Replace($lock, ('${1}' + $newVersion + '${2}'), 1)
        Set-Content -LiteralPath $lockPath -Value $lock -NoNewline -Encoding utf8
    }

    Write-Step "提交版本号"
    Invoke-Git @('add', '--', 'Cargo.toml')
    if (Test-Path -LiteralPath $lockPath) {
        Invoke-Git @('add', '--', 'Cargo.lock')
    }
    Invoke-Git @('commit', '-m', "chore: 版本 $newVersion")
    $committed = $true

    Write-Step "打标签 $tag"
    Invoke-Git @('tag', '-a', $tag, '-m', "RustShot $newVersion")
    $tagged = $true

    Write-Step "推送 $branch 与 $tag 到 $Remote"
    Invoke-Git @('push', '--atomic', $Remote, $branch, $tag)

    Write-Host ''
    Write-Host "已发布 $tag（$newVersion）。GitHub Actions 开始构建，稍后在 Releases 页面生成安装包。" -ForegroundColor Green
}
catch {
    Write-Host ''
    Write-Host "发版失败：$($_.Exception.Message)" -ForegroundColor Red
    if (-not $committed) {
        Write-Host '提示：Cargo.toml / Cargo.lock 可能已被改写，可用 git checkout -- Cargo.toml Cargo.lock 还原。'
    }
    elseif (-not $tagged) {
        Write-Host '提示：版本提交已生成，但标签未打；修好问题后重新运行会因版本号相同而失败，可手动 git tag 继续。'
    }
    else {
        Write-Host "提示：本地标签 $tag 已存在，网络恢复后执行 git push --atomic $Remote $branch $tag 补推。"
    }
    exit 1
}
finally {
    Pop-Location
}
