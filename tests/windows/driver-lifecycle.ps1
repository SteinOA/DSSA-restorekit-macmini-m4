# Runs on a disposable GitHub machine only. It adds and removes trusted
# certificates and driver packages, so it must never run on a user's PC.
# There is no Mac here: it says nothing about whether the driver binds to one.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Helper,
    [Parameter(Mandatory)][string]$CrashHelper,
    [Parameter(Mandatory)][string]$Inf
)
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This test belongs on a disposable GitHub machine.' }

$subject = 'CN=DSSA Mac mini M4 Restore Driver'
$stores = 'Root', 'TrustedPublisher', 'My'
$root = Join-Path $env:ProgramData 'DSSA'
$infDir = Join-Path $env:windir 'INF'
$ourHash = (Get-FileHash -LiteralPath $Inf -Algorithm SHA256).Hash

function Invoke-Helper($Exe, $Action, $Expected) {
    $null | & $Exe $Action | Out-Host
    if ($LASTEXITCODE -ne $Expected) { throw "$Action gave exit $LASTEXITCODE, expected $Expected" }
}
function Get-Ours {
    @(Get-ChildItem -LiteralPath $infDir -Filter 'oem*.inf' | Where-Object {
        (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash -eq $ourHash
    })
}
function Get-OurCerts($Store) {
    @(Get-ChildItem "Cert:\LocalMachine\$Store" | Where-Object { $_.Subject -ceq $subject })
}
function Get-Snapshot {
    $map = @{}
    Get-ChildItem -LiteralPath $infDir -Filter 'oem*.inf' | ForEach-Object {
        $map[$_.Name] = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
    }
    $map
}
function Assert-NothingLeft($Before) {
    if ((Get-Ours).Count) { throw 'Our package is still there.' }
    foreach ($store in $stores) { if ((Get-OurCerts $store).Count) { throw "Our certificate is still in $store." } }
    if (Test-Path -LiteralPath $root) { throw "$root is still there." }
    $after = Get-Snapshot
    foreach ($name in $Before.Keys) {
        if ($after[$name] -ne $Before[$name]) { throw "Another package changed: $name" }
    }
}

$before = Get-Snapshot
Invoke-Helper $Helper verify 3

Write-Host '--- install, check, second install refused'
Invoke-Helper $Helper install 0
Invoke-Helper $Helper verify 0
if ((Get-Ours).Count -ne 1) { throw 'Expected exactly one published package.' }
$root1 = Get-OurCerts Root
$publisher = Get-OurCerts TrustedPublisher
if ($root1.Count -ne 1 -or $publisher.Count -ne 1 -or $root1[0].Thumbprint -ne $publisher[0].Thumbprint) { throw 'Trust is wrong.' }
if ((Get-OurCerts My).Count) { throw 'The signing certificate was left behind.' }
if ($root1[0].HasPrivateKey) { throw 'A private key was left behind.' }
if (Test-Path -LiteralPath (Join-Path $root 'work')) { throw 'The work folder was left behind.' }
$usersMayWrite = (Get-Acl -LiteralPath $root).Access | Where-Object {
    $_.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value -notin 'S-1-5-18', 'S-1-5-32-544' -and
    [int]($_.FileSystemRights -band [Security.AccessControl.FileSystemRights]'Write,Delete,ChangePermissions,TakeOwnership') -ne 0
}
if ($usersMayWrite) { throw 'Someone other than administrators can write to the folder.' }
if ((Get-Content -LiteralPath (Join-Path $root 'journal.txt') -Raw) -match 'ECID|VID_05AC') { throw 'The journal holds a device identity.' }
Invoke-Helper $Helper install 1
Invoke-Helper $Helper verify 0

Write-Host '--- cleanup refuses during a restore'
$mutex = [Threading.Mutex]::new($false, 'Global\DSSA-Mac-mini-M4-Restore-Running')
Invoke-Helper $Helper remove 1
Invoke-Helper $Helper verify 0
$mutex.Dispose()

Write-Host '--- remove, twice'
Invoke-Helper $Helper remove 0
Assert-NothingLeft $before
Invoke-Helper $Helper remove 0
Assert-NothingLeft $before

Write-Host '--- process killed after each journal entry'
foreach ($entry in 1..7) {
    Write-Host "crash after entry $entry"
    $env:DSSA_CRASH_AT = "$entry"
    Invoke-Helper $CrashHelper install 99
    Remove-Item Env:DSSA_CRASH_AT
    # After the last entry the install is complete, so only the exit was lost.
    Invoke-Helper $Helper verify $(if ($entry -eq 7) { 0 } else { 1 })
    Invoke-Helper $Helper install 1
    Invoke-Helper $Helper remove 0
    Assert-NothingLeft $before
}

Write-Host '--- a key left by a crash before the first journal entry'
$left = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject -CertStoreLocation Cert:\LocalMachine\My -Provider 'Microsoft Software Key Storage Provider'
$keyName = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($left).Key.KeyName
Invoke-Helper $Helper verify 1
Invoke-Helper $Helper remove 0
Assert-NothingLeft $before
$provider = [Security.Cryptography.CngProvider]::MicrosoftSoftwareKeyStorageProvider
if ([Security.Cryptography.CngKey]::Exists($keyName, $provider, [Security.Cryptography.CngKeyOpenOptions]::MachineKey)) { throw 'The private key is still there.' }

Write-Host '--- a package with the same name and another hash is left alone'
$foreignDir = Join-Path $env:RUNNER_TEMP 'foreign'
New-Item -ItemType Directory -Path $foreignDir | Out-Null
$foreignInf = Join-Path $foreignDir (Split-Path -Leaf $Inf)
Set-Content -LiteralPath $foreignInf -Value ((Get-Content -LiteralPath $Inf -Raw) + "; another package`n") -NoNewline -Encoding ascii
$foreignHash = (Get-FileHash -LiteralPath $foreignInf -Algorithm SHA256).Hash
$foreignCat = Join-Path $foreignDir 'macmini_restore_1905.cat'
$foreignCert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=DSSA Lifecycle Test Foreign' -CertStoreLocation Cert:\LocalMachine\My
New-FileCatalog -Path $foreignDir -CatalogFilePath $foreignCat -CatalogVersion 2 | Out-Null
Set-AuthenticodeSignature -FilePath $foreignCat -Certificate $foreignCert | Out-Null
foreach ($name in 'Root', 'TrustedPublisher') {
    $store = [Security.Cryptography.X509Certificates.X509Store]::new($name, [Security.Cryptography.X509Certificates.StoreLocation]::LocalMachine)
    try { $store.Open([Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite); $store.Add($foreignCert) } finally { $store.Close() }
}
& "$env:windir\System32\pnputil.exe" /add-driver $foreignInf | Out-Host
if ($LASTEXITCODE -ne 0) { throw "Could not add the foreign package: $LASTEXITCODE" }
$withForeign = Get-Snapshot
$foreignName = @($withForeign.Keys | Where-Object { $withForeign[$_] -eq $foreignHash })
if ($foreignName.Count -ne 1) { throw 'Could not find the foreign package.' }
Invoke-Helper $Helper install 0
Invoke-Helper $Helper remove 0
Assert-NothingLeft $withForeign
& "$env:windir\System32\pnputil.exe" /delete-driver $foreignName[0] | Out-Host

Write-Host '--- a planted link is refused and its target left alone'
$target = Join-Path $env:RUNNER_TEMP 'planted'
New-Item -ItemType Directory -Path $target | Out-Null
New-Item -ItemType Junction -Path $root -Target $target | Out-Null
Invoke-Helper $Helper remove 1
Invoke-Helper $Helper install 1
if ((Get-ChildItem -LiteralPath $target -Force).Count) { throw 'Something was written through the link.' }
if ((Get-OurCerts My).Count -or (Get-Ours).Count) { throw 'Install went ahead through a link.' }
[IO.Directory]::Delete($root)

Assert-NothingLeft $before
Write-Host 'Lifecycle passed. This machine had no Mac, so the driver has not been bound to a device.'
# The last helper call was meant to fail, and its exit code would become ours.
exit 0
