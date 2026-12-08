# Skill Garden CLI Installer
$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$CliName = "skillgarden"

$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

if ($isAdmin) {
    $targetDir = "C:\Program Files\skillgarden"
    if (-not (Test-Path $targetDir)) { New-Item -ItemType Directory -Path $targetDir -Force | Out-Null }
    Copy-Item -Path "$ScriptDir\$CliName.exe" -Destination "$targetDir\$CliName.exe" -Force

    $oldPath = [Environment]::GetEnvironmentVariable("Path", "Machine")
    if ($oldPath -notlike "*$targetDir*") {
        [Environment]::SetEnvironmentVariable("Path", "$oldPath;$targetDir", "Machine")
    }
} else {
    $targetDir = "$env:USERPROFILE\.skillgarden\bin"
    if (-not (Test-Path $targetDir)) { New-Item -ItemType Directory -Path $targetDir -Force | Out-Null }
    Copy-Item -Path "$ScriptDir\$CliName.exe" -Destination "$targetDir\$CliName.exe" -Force

    $oldPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($oldPath -notlike "*$targetDir*") {
        [Environment]::SetEnvironmentVariable("Path", "$oldPath;$targetDir", "User")
    }
}

$env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User")

# 安装随包下发的 config.toml 到 ~/.skillgarden/config.toml。
# CLI 只从这个路径读 server / token，不装进来 whoami 就会报「未配置服务器地址」。
$configSource = Join-Path $ScriptDir "config.toml"
$configDir = "$env:USERPROFILE\.skillgarden"
$configTarget = Join-Path $configDir "config.toml"
if (Test-Path $configSource) {
    if (-not (Test-Path $configDir)) { New-Item -ItemType Directory -Path $configDir -Force | Out-Null }
    if (Test-Path $configTarget) {
        $backup = "$configTarget.bak"
        Copy-Item -Path $configTarget -Destination $backup -Force
        Write-Host "existing config backed up to $backup"
    }
    Copy-Item -Path $configSource -Destination $configTarget -Force
    Write-Host "config written to $configTarget"
} else {
    Write-Warning "config.toml not found next to installer; run 'skillgarden login <server>' later"
}

Write-Host "skillgarden installed and added to PATH"
