<#
.SYNOPSIS
  Big-mailbox check on Windows (roadmap COR-A2): builds the store probe from the current
  checkout and runs it on 150,000 synthetic messages, then writes a short report.

.DESCRIPTION
  Run from the repository root (for example C:\dev\ibercorreo) after `git pull`:
      powershell -ExecutionPolicy Bypass -File packaging\windows\bigmailbox-check.ps1
  Optional: -Count 150000, -Out report.txt.
  It reads and writes nothing of your mail: the probe makes its own synthetic store in the
  temporary folder and deletes it. It needs Rust (cargo) on PATH.
  The report shows start-up memory, undo snapshot cost and save/load times on Windows.
  The check of the real window (does it stay responsive while your 43,000-message mailbox saves
  and indexes) is by hand: see the last lines of the report.
  This script has not been run on Windows by its author.
#>
param(
    [int]$Count = 150000,
    [string]$Out = "bigmailbox-report.txt"
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path "Cargo.toml")) { throw "Run this from the repository root." }
$store = Join-Path $env:TEMP "tinta-memprobe\store.json"
if (Test-Path (Split-Path $store)) { Remove-Item -Recurse -Force (Split-Path $store) }

function Run($label, $cmdArgs) {
    "== $label ==" | Tee-Object -FilePath $Out -Append
    & cargo run --release -q -p ibercorreo-store --example memprobe -- @cmdArgs 2>&1 | Tee-Object -FilePath $Out -Append
}

"Tinta Correo big-mailbox check, $(Get-Date -Format s), commit $(git rev-parse --short HEAD)" | Set-Content $Out
Run "build, save, snapshots" @($Count, $store)
Run "start with the saved store" @($Count, $store)
Remove-Item -Recurse -Force (Split-Path $store) -ErrorAction SilentlyContinue
@"

By hand (about 5 minutes): open Tinta Correo with your large mailbox, press F9 and keep
moving the window, scrolling the list and opening messages while it syncs, saves and
indexes. Note any moment the window stops answering for more than a second.
Memory numbers above are "VmRSS" on Linux and read 0 on Windows: read the app's memory
in Task Manager (Details, ibercorreo.exe) at start and after the sync.
"@ | Tee-Object -FilePath $Out -Append
"Report written to $Out"
