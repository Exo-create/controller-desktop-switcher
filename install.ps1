<#
.SYNOPSIS
Installe, met à jour ou retire Controller Desktop Switcher sous Windows, depuis cette copie du
dépôt (git clone), pour l'utilisateur seul et sans droits administrateur. Même principe que
install.sh sous Linux : dernière release (ou main avec -Dev), construction, installation.

.EXAMPLE
.\install.ps1              install or update to the latest release (tag vX.Y.Z), then open cds
.\install.ps1 -Dev         the latest commit of main instead (development version)
.\install.ps1 -Here        the code of this folder as it is (no git command)
.\install.ps1 -Update      what "cds update" runs: no questions, cds is not opened
.\install.ps1 -Uninstall   remove it (asks whether to delete your settings too;
                           -KeepSettings: keep them without asking)
#>
param(
    [switch] $Update,
    [switch] $Dev,
    [switch] $Here,
    [switch] $NoOpen,
    [switch] $Uninstall,
    [switch] $KeepSettings
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3
# Empreinte de ce script tel qu'il a été lu : si la version choisie plus bas en a un autre,
# c'est le nouveau qui fait la suite. .NET plutôt que Get-FileHash : ce module n'est pas
# toujours chargeable (mise à jour lancée en arrière-plan par le service).
function Get-ScriptHash {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($PSCommandPath))) } finally { $sha.Dispose() }
}
$SelfHash = Get-ScriptHash

$App = 'Controller Desktop Switcher'
$Dest = Join-Path $env:LOCALAPPDATA "Programs\$App"
$State = Join-Path $env:LOCALAPPDATA 'controller-desktop-switcher'
$Settings = Join-Path $env:APPDATA 'controller-desktop-switcher'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) "$App.lnk"
# Chaîne d'outils GNU : elle n'a pas besoin de Visual Studio (ni de droits administrateur).
$Toolchain = 'stable-x86_64-pc-windows-gnu'
$Programs = 'cds.exe', 'cds-daemon.exe', 'cds-service.exe', 'cds-probe.exe'
$ProfileMarker = '# Controller Desktop Switcher'

function Say([string] $text) { Write-Host "==> $text" -ForegroundColor Cyan }
function Assert-Ok([string] $what) { if ($LASTEXITCODE -ne 0) { throw "$what failed (exit code $LASTEXITCODE)." } }
# Fichier texte en UTF-8 sans BOM (lu par cds ; Set-Content de PowerShell 5.1 écrirait en ANSI).
function Write-Text([string] $path, [string] $text) { [IO.File]::WriteAllText($path, $text) }

# ---- PATH de l'utilisateur (HKCU\Environment, sans développer les %VARIABLES%) ----
function Get-UserPath { [string] (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames') }
function Set-UserPath([string] $value) {
    Set-ItemProperty -Path 'HKCU:\Environment' -Name Path -Value $value -Type ExpandString
    # Prévenir les programmes ouverts (nouveaux terminaux) : .NET diffuse le changement.
    [Environment]::SetEnvironmentVariable('CDS_PATH_REFRESH', '1', 'User')
    [Environment]::SetEnvironmentVariable('CDS_PATH_REFRESH', $null, 'User')
}
function Test-SameDir([string] $a, [string] $b) { $a.TrimEnd('\') -ieq $b.TrimEnd('\') }
function Get-PathEntries { @((Get-UserPath) -split ';' | Where-Object { $_ }) }

function Stop-Cds {
    $daemon = Join-Path $Dest 'cds-daemon.exe'
    if (Test-Path $daemon) { & $daemon stop | Out-Null }
}

function Test-CdsRunning {
    $daemon = Join-Path $Dest 'cds-daemon.exe'
    (Test-Path $daemon) -and ((& $daemon status) -match 'cds-daemon: running')
}

function Get-ProfilePaths {
    $documents = [Environment]::GetFolderPath('MyDocuments')
    'PowerShell', 'WindowsPowerShell' | ForEach-Object { Join-Path (Join-Path $documents $_) 'Microsoft.PowerShell_profile.ps1' }
}

# ---- désinstallation ---------------------------------------------------------
if ($Uninstall) {
    Say "Removing $App"
    Stop-Cds   # arrête le service et retire le démarrage avec Windows
    if (@(Get-PathEntries | Where-Object { Test-SameDir $_ $Dest }).Count -gt 0) {
        Set-UserPath ((Get-PathEntries | Where-Object { -not (Test-SameDir $_ $Dest) }) -join ';')
    }
    Remove-Item $Shortcut -ErrorAction SilentlyContinue
    Remove-Item $Dest -Recurse -Force -ErrorAction SilentlyContinue
    foreach ($p in Get-ProfilePaths) {
        if (Test-Path $p) {
            $kept = @(Get-Content $p | Where-Object { $_ -notlike "*$ProfileMarker" })
            Set-Content -Path $p -Value $kept -Encoding UTF8
        }
    }
    $answer = if ($KeepSettings) { 'n' } else { Read-Host 'Also delete your settings and log? [y/N]' }
    if ($answer -match '^(y|yes)$') {
        Remove-Item $Settings, $State -Recurse -Force -ErrorAction SilentlyContinue
    } else {
        Remove-Item (Join-Path $State 'source-dir') -ErrorAction SilentlyContinue
    }
    Say 'Done.'
    return
}

# ---- installation / mise à jour -----------------------------------------------
Set-Location $PSScriptRoot

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'git is needed: winget install --id Git.Git' }
function Use-Main {
    git checkout --quiet main
    Assert-Ok 'git checkout main'
    git pull --ff-only
    Assert-Ok 'git pull'
}
if ($Here) {
    if ($env:CDS_INSTALL_CONTINUE) { Say 'Continuing with the installation script of this version' }
    else { Say 'Building the code of this folder as it is (-Here)' }
} elseif ($Dev) {
    Say 'Getting the development version (latest commit of main)'
    Use-Main
} else {
    Say 'Getting the latest release'
    git fetch --quiet --tags origin
    Assert-Ok 'git fetch'
    # Dernière release : le plus grand tag vX.Y.Z (préversions ignorées).
    $tag = git tag -l 'v[0-9]*' |
        Where-Object { $_ -match '^v\d+\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Substring(1) } |
        Select-Object -Last 1
    if (-not $tag) {
        Say 'No release is published yet: installing the development version (main)'
        Use-Main
    } else {
        git -c advice.detachedHead=false checkout --quiet $tag
        Assert-Ok "git checkout $tag"
        Say "Release $tag"
    }
}

# La version choisie a un autre install.ps1 : ce script-ci est celui de l'ancienne version et
# ferait les anciennes étapes. On passe la main au nouveau, sur la version déjà choisie
# (-Here : pas de nouveau git checkout, donc pas de boucle).
if (-not $Here -and (Get-ScriptHash) -ne $SelfHash) {
    Say 'The installation script changed in this version: running the new one'
    $env:CDS_INSTALL_CONTINUE = '1'
    try { & $PSCommandPath -Here -Update:$Update -NoOpen:$NoOpen }
    finally { Remove-Item Env:CDS_INSTALL_CONTINUE -ErrorAction SilentlyContinue }
    return
}

# Rust (rustup), installé pour l'utilisateur s'il manque.
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) { $env:Path = "$cargoBin;$env:Path" }
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    Say 'Installing Rust (rustup) with winget, for your user'
    # Hôte GNU : rustup ne propose pas d'installer Visual Studio (gros, et droits administrateur).
    winget install --id Rustlang.Rustup --exact --source winget --accept-package-agreements --accept-source-agreements `
        --override '-y --default-host x86_64-pc-windows-gnu --default-toolchain stable --profile minimal'
    Assert-Ok 'winget install Rustlang.Rustup'
    if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
        throw 'rustup was installed but is not visible yet: open a new terminal and run this again.'
    }
}
Say "Preparing the Rust toolchain ($Toolchain)"
rustup toolchain install $Toolchain --profile minimal
Assert-Ok 'rustup toolchain install'

# dlltool : des dépendances (windows-sys 0.61 et suivants) déclarent les fonctions Windows en
# « raw-dylib » ; avec la chaîne GNU, rustc appelle alors un programme dlltool, absent d'une
# installation de Rust sans MinGW. Celui de LLVM, fourni par rustup (composant llvm-tools), le
# remplace : llvm-ar se comporte en dlltool quand son nom contient « dlltool ».
Say 'Preparing dlltool (from the LLVM tools of rustup)'
rustup component add llvm-tools --toolchain $Toolchain
Assert-Ok 'rustup component add llvm-tools'
$sysroot = (& rustc "+$Toolchain" --print sysroot | Out-String).Trim()
Assert-Ok 'rustc --print sysroot'
$llvmBin = Join-Path $sysroot 'lib\rustlib\x86_64-pc-windows-gnu\bin'
$llvmDlltool = @('llvm-dlltool.exe', 'llvm-ar.exe') | ForEach-Object { Join-Path $llvmBin $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $llvmDlltool) { throw "llvm-ar.exe was not found in $llvmBin." }
$tools = Join-Path $PSScriptRoot 'target\cds-tools'
New-Item -ItemType Directory -Force -Path $tools | Out-Null
Copy-Item $llvmDlltool (Join-Path $tools 'dlltool.exe') -Force
# Ses DLL éventuelles, à côté de la copie.
Get-ChildItem -Path $llvmBin -Filter '*.dll' -ErrorAction SilentlyContinue | Copy-Item -Destination $tools -Force

Say 'Building (several minutes the first time)'
# Ce dlltool d'abord (rustc le cherche dans le PATH), pour la construction seulement.
$pathBefore = $env:Path
$env:Path = "$tools;$env:Path"
try {
    cargo "+$Toolchain" build --release --locked
    Assert-Ok 'cargo build'
} finally { $env:Path = $pathBefore }
$built = Join-Path $PSScriptRoot 'target\release'

$wasRunning = Test-CdsRunning
Stop-Cds
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
foreach ($exe in $Programs) {
    $target = Join-Path $Dest $exe
    if (Test-Path $target) {
        Remove-Item "$target.old" -Force -ErrorAction SilentlyContinue
        # Un programme en cours d'exécution (cds.exe qui lance cette mise à jour) ne peut pas
        # être supprimé, mais il peut être renommé : la copie suivante le remplace.
        try { Remove-Item $target -Force } catch { Rename-Item $target "$exe.old" -Force }
    }
    Copy-Item (Join-Path $built $exe) $target
}
New-Item -ItemType Directory -Force -Path (Join-Path $Dest 'docs') | Out-Null
Copy-Item README.md, LICENSE, INSTALL.md, SECURITY.md $Dest
Copy-Item docs\USER_GUIDE.md (Join-Path $Dest 'docs')
Write-Text (Join-Path $Dest 'installed-commit') ((git rev-parse HEAD).Trim())

# Pour « cds update » : où se trouve cette copie du dépôt.
New-Item -ItemType Directory -Force -Path $State | Out-Null
Write-Text (Join-Path $State 'source-dir') $PSScriptRoot

if (@(Get-PathEntries | Where-Object { Test-SameDir $_ $Dest }).Count -eq 0) {
    Say 'Adding cds to your PATH (your user only)'
    Set-UserPath ((@(Get-PathEntries) + $Dest) -join ';')
}
if (-not (($env:Path -split ';') | Where-Object { $_ -and (Test-SameDir $_ $Dest) })) { $env:Path = "$env:Path;$Dest" }

# Entrée du menu Démarrer.
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($Shortcut)
$link.TargetPath = Join-Path $Dest 'cds.exe'
$link.WorkingDirectory = $Dest
$link.Description = 'Settings and status'
$link.Save()

# Autocomplétion de cds dans PowerShell : une ligne par profil, ajoutée une seule fois.
$line = "if (Get-Command cds -ErrorAction SilentlyContinue) { cds completions powershell | Out-String | Invoke-Expression }  $ProfileMarker"
foreach ($p in Get-ProfilePaths) {
    $present = (Test-Path $p) -and (Select-String -Path $p -SimpleMatch $ProfileMarker -Quiet)
    if (-not $present) {
        New-Item -ItemType Directory -Force -Path (Split-Path $p) | Out-Null
        Add-Content -Path $p -Value $line -Encoding UTF8
    }
}

# Service : démarré à la première installation ; après une mise à jour, seulement s'il tournait.
if (-not $Update -or $wasRunning) {
    Say 'Starting the service (and with Windows from now on)'
    & (Join-Path $Dest 'cds-daemon.exe') start
    Assert-Ok 'cds-daemon start'
}

$policy = Get-ExecutionPolicy -Scope CurrentUser
if ($policy -eq 'Undefined') { $policy = Get-ExecutionPolicy }
if (-not $Update -and $policy -in 'Restricted', 'AllSigned') {
    Write-Host "Note: PowerShell does not run profile scripts with the '$policy' execution policy, so tab completion stays off." -ForegroundColor Yellow
    Write-Host '      To turn it on (no administrator rights): Set-ExecutionPolicy -Scope CurrentUser RemoteSigned' -ForegroundColor Yellow
}

if ($Update -or $NoOpen) {
    Say 'Done.'
} else {
    Say 'Done. Opening the interface (q to quit). Later, in any new terminal: cds'
    & (Join-Path $Dest 'cds.exe')
}
