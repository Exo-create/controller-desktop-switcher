# Installe ou met à jour Controller Desktop Switcher sous Windows, en une commande,
# sans droits administrateur pour le programme lui-même.
#
# Le dépôt est privé : tout passe par la CLI GitHub (gh), installée avec winget si besoin.
# Depuis une copie du dépôt :   .\install.ps1
# Sans copie (une seule ligne, gh déjà connecté) :
#   gh api -H "Accept: application/vnd.github.raw" repos/Exo-create/controller-desktop-switcher/contents/install.ps1 | Out-String | Invoke-Expression
#
# Ensuite, les mises à jour se font avec :  cds update

& {
    $Repo = 'Exo-create/controller-desktop-switcher'

    function Say([string] $text) { Write-Host "==> $text" -ForegroundColor Cyan }
    function Fail([string] $text) { Write-Host "error: $text" -ForegroundColor Red; throw $text }

    # 1. La CLI GitHub.
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
            Fail 'winget is not available: install "App Installer" from the Microsoft Store, then run this again.'
        }
        Say 'Installing the GitHub CLI with winget (Windows may ask for approval once: this is for gh, not for Controller Desktop Switcher)'
        winget install --id GitHub.cli --exact --source winget --accept-package-agreements --accept-source-agreements
        # Cette fenêtre ne voit pas encore le nouveau PATH : on le relit.
        $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
        if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
            Fail 'the GitHub CLI was installed but is not visible yet: open a new terminal and run this again.'
        }
    }

    # 2. Connexion à GitHub (le dépôt est privé).
    gh auth status 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Say 'Signing in to GitHub'
        gh auth login
        if ($LASTEXITCODE -ne 0) { Fail 'GitHub sign-in did not succeed.' }
    }

    # 3. Dernier installateur publié.
    Say 'Downloading the latest release'
    $dir = Join-Path $env:TEMP 'controller-desktop-switcher-update'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Remove-Item -Path (Join-Path $dir '*-windows-setup.exe') -ErrorAction SilentlyContinue
    gh release download --repo $Repo --pattern '*-windows-setup.exe' --dir $dir --clobber
    if ($LASTEXITCODE -ne 0) { Fail 'download failed (has a release been published on GitHub?).' }
    $setup = Get-ChildItem -Path $dir -Filter '*-windows-setup.exe' | Select-Object -First 1
    if (-not $setup) { Fail 'the release has no Windows installer.' }

    # 4. Installation sans questions ; le service démarre, cds est ajouté au PATH.
    Say "Installing $($setup.Name)"
    $process = Start-Process -FilePath $setup.FullName -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/MERGETASKS=startservice,addtopath' -Wait -PassThru
    if ($process.ExitCode -ne 0) { Fail "the installer failed (exit code $($process.ExitCode))." }

    # 5. Autocomplétion de cds dans PowerShell : une ligne dans les profils, ajoutée une seule fois.
    $line = 'if (Get-Command cds -ErrorAction SilentlyContinue) { cds completions powershell | Out-String | Invoke-Expression }  # Controller Desktop Switcher'
    $documents = [Environment]::GetFolderPath('MyDocuments')
    foreach ($folder in 'PowerShell', 'WindowsPowerShell') {
        $profilePath = Join-Path (Join-Path $documents $folder) 'Microsoft.PowerShell_profile.ps1'
        $present = (Test-Path $profilePath) -and (Select-String -Path $profilePath -SimpleMatch 'cds completions powershell' -Quiet)
        if (-not $present) {
            New-Item -ItemType Directory -Force -Path (Split-Path $profilePath) | Out-Null
            Add-Content -Path $profilePath -Value $line
        }
    }
    $policy = Get-ExecutionPolicy -Scope CurrentUser
    if ($policy -eq 'Undefined') { $policy = Get-ExecutionPolicy }
    if ($policy -in 'Restricted', 'AllSigned') {
        Write-Host "Note: PowerShell does not run profile scripts with the '$policy' execution policy, so tab completion stays off." -ForegroundColor Yellow
        Write-Host '      To turn it on (no administrator rights): Set-ExecutionPolicy -Scope CurrentUser RemoteSigned' -ForegroundColor Yellow
    }

    Say 'Done. Open a new terminal and type: cds   (or cds help)'
}
