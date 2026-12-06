# Vérifie que install.ps1 passe la main au install.ps1 de la version qu'il installe quand
# celui-ci a changé (sinon l'ancien script ferait les anciennes étapes).
# Dépôt jetable : release v1.0.0 = l'install.ps1 actuel, release v1.1.0 = un install.ps1
# remplacé par un témoin. On lance celui de v1.0.0 : c'est le témoin qui doit finir le travail.
# Rien n'est construit ni installé (le témoin s'arrête avant).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("cds-handover-" + [guid]::NewGuid())
function G { git -c user.name=test -c user.email=test@example.invalid -c init.defaultBranch=main -c core.autocrlf=false @args; if ($LASTEXITCODE) { throw "git $args failed" } }
try {
    G init -q --bare "$tmp/origin.git"
    G init -q "$tmp/clone"
    Set-Location "$tmp/clone"
    G remote add origin "$tmp/origin.git"
    Copy-Item (Join-Path $root 'install.ps1') install.ps1
    G add -A; G commit -q -m one; G tag v1.0.0
    Set-Content install.ps1 -Encoding UTF8 -Value @'
param([switch] $Update, [switch] $Dev, [switch] $Here, [switch] $NoOpen)
"new script: Here=$Here Update=$Update NoOpen=$NoOpen continue=$env:CDS_INSTALL_CONTINUE" | Set-Content (Join-Path $PSScriptRoot 'ran')
'@
    G add -A; G commit -q -m two; G tag v1.1.0
    G push -q origin main --tags
    G -c advice.detachedHead=false checkout -q v1.0.0
    G tag -d v1.1.0 | Out-Null   # comme un clone qui ne connaît pas encore la nouvelle release

    & ./install.ps1 -Update
    $expected = 'new script: Here=True Update=True NoOpen=False continue=1'
    $got = (Get-Content ran -Raw).Trim()
    if ($got -ne $expected) { throw "expected '$expected', got '$got'" }
    if ((git describe --tags) -ne 'v1.1.0') { throw 'not on v1.1.0' }
    "PASS: the installation script of the new release took over ($got)"
} finally {
    Set-Location $root
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
