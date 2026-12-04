<#
.SYNOPSIS
  Dry run of sign.ps1 with a throwaway self-signed certificate, before the real one arrives.

.DESCRIPTION
  Makes a code-signing certificate valid for one day in the current user's store (no admin, no
  prompt), copies the given files to a scratch folder and signs the copies twice through sign.ps1:
  once as a .pfx file (WINDOWS_CERTIFICATE) and once by thumbprint from the store
  (WINDOWS_CERTIFICATE_SHA1, the way a Certum SimplySign or smart-card certificate signs). The
  originals are never touched.

  The test certificate is not trusted, so sign.ps1's last step, `signtool verify /pa`, fails with
  "not trusted"; that failure is expected and checked for. Each copy must then carry a signature
  from the test certificate with an RFC 3161 timestamp. With -TrustTestRoot the certificate is
  also added to the current user's Root store (Windows asks for confirmation, twice: when adding
  and when removing it), and verify must pass. The certificate is removed at the end.

  Needs signtool.exe (Windows SDK) and network access to the timestamp server.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File packaging/windows/test-sign.ps1 dist/ibercorreo.exe dist/tinta-correo.msi
#>
param(
  [Parameter(Mandatory = $true, ValueFromRemainingArguments = $true)]
  [string[]] $Files,
  [switch] $TrustTestRoot
)
$ErrorActionPreference = 'Stop'

$signScript = Join-Path $PSScriptRoot 'sign.ps1'
$shell = if (Get-Command pwsh -ErrorAction SilentlyContinue) { 'pwsh' } else { 'powershell' }
$work = Join-Path ([IO.Path]::GetTempPath()) "tinta-test-sign-$([IO.Path]::GetRandomFileName())"
New-Item -ItemType Directory -Path $work | Out-Null
$cert = $null
$rootCopy = $null
$failures = @()
$savedEnv = @{}
foreach ($name in 'WINDOWS_CERTIFICATE', 'WINDOWS_CERTIFICATE_PASSWORD', 'WINDOWS_CERTIFICATE_SHA1') {
  $savedEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}

# Runs sign.ps1 in a child shell (it exits on errors) and returns its exit code and output.
function Invoke-Sign([string[]] $Targets) {
  # Windows PowerShell turns a child's stderr into errors; they are output here, not failures.
  $ErrorActionPreference = 'Continue'
  $output = & $shell -NoProfile -ExecutionPolicy Bypass -File $signScript @Targets 2>&1 | Out-String
  return @{ Code = $LASTEXITCODE; Output = $output }
}

function Test-Copies([string] $Mode, [string[]] $Targets) {
  $result = Invoke-Sign $Targets
  Write-Output "---- sign.ps1 ($Mode), exit code $($result.Code)"
  Write-Output $result.Output.Trim()
  if ($TrustTestRoot) {
    if ($result.Code -ne 0) { $script:failures += "$Mode`: sign.ps1 failed although the test root is trusted" }
  }
  elseif ($result.Code -eq 0) {
    $script:failures += "$Mode`: verify passed with an untrusted certificate (was it trusted elsewhere?)"
  }
  elseif ($result.Output -notmatch 'not trusted') {
    $script:failures += "$Mode`: sign.ps1 failed for another reason than the untrusted test root"
  }
  foreach ($file in $Targets) {
    $sig = Get-AuthenticodeSignature -FilePath $file
    $signer = if ($sig.SignerCertificate) { $sig.SignerCertificate.Thumbprint } else { '-' }
    $stamped = [bool]$sig.TimeStamperCertificate
    Write-Output ("{0}: status {1}, signer {2}, timestamp {3}" -f (Split-Path $file -Leaf), $sig.Status, $signer, $stamped)
    if ($signer -ne $cert.Thumbprint) { $script:failures += "$Mode`: $file is not signed by the test certificate" }
    if (-not $stamped) { $script:failures += "$Mode`: $file has no timestamp" }
    if ($TrustTestRoot -and [string]$sig.Status -ne 'Valid') { $script:failures += "$Mode`: $file signature is $($sig.Status)" }
  }
}

try {
  $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Tinta Office signing dry run (test only)' `
    -CertStoreLocation Cert:\CurrentUser\My -KeyExportPolicy Exportable -KeyAlgorithm RSA -KeyLength 3072 `
    -HashAlgorithm SHA256 -NotAfter (Get-Date).AddDays(1)
  Write-Output "Test certificate $($cert.Thumbprint) (valid until $($cert.NotAfter))"
  if ($TrustTestRoot) {
    $public = Join-Path $work 'test.cer'
    Export-Certificate -Cert $cert -FilePath $public | Out-Null
    $rootCopy = Import-Certificate -FilePath $public -CertStoreLocation Cert:\CurrentUser\Root
  }

  $password = [Guid]::NewGuid().ToString('N')
  $pfx = Join-Path $work 'test.pfx'
  Export-PfxCertificate -Cert $cert -FilePath $pfx -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null

  foreach ($mode in 'pfx', 'store') {
    $dir = Join-Path $work $mode
    New-Item -ItemType Directory -Path $dir | Out-Null
    $targets = foreach ($file in $Files) {
      $copy = Join-Path $dir (Split-Path $file -Leaf)
      Copy-Item -Path $file -Destination $copy
      $copy
    }
    if ($mode -eq 'pfx') {
      $env:WINDOWS_CERTIFICATE = [Convert]::ToBase64String([IO.File]::ReadAllBytes($pfx))
      $env:WINDOWS_CERTIFICATE_PASSWORD = $password
      $env:WINDOWS_CERTIFICATE_SHA1 = $null
    }
    else {
      $env:WINDOWS_CERTIFICATE = $null
      $env:WINDOWS_CERTIFICATE_PASSWORD = $null
      $env:WINDOWS_CERTIFICATE_SHA1 = $cert.Thumbprint
    }
    Test-Copies $mode $targets
  }
}
finally {
  foreach ($name in $savedEnv.Keys) { [Environment]::SetEnvironmentVariable($name, $savedEnv[$name]) }
  if ($rootCopy) { Remove-Item -Path "Cert:\CurrentUser\Root\$($rootCopy.Thumbprint)" -ErrorAction SilentlyContinue }
  if ($cert) { Remove-Item -Path "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey -ErrorAction SilentlyContinue }
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

if ($failures) {
  Write-Output '---- FAILED'
  $failures | ForEach-Object { Write-Output "  $_" }
  exit 1
}
Write-Output '---- signing dry run passed'
