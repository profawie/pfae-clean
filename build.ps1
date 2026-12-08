<#
.SYNOPSIS
Build pfae-clean release binaries into dist\ (Windows version of build.sh).

.DESCRIPTION
  .\build.ps1                     run tests, build for this machine
  .\build.ps1 <target>...         build for specific Rust targets, e.g.
                                  x86_64-pc-windows-msvc aarch64-pc-windows-msvc
                                  x86_64-unknown-linux-gnu (needs zig + cargo-zigbuild)

Set $env:SKIP_TESTS = 1 to skip `cargo test`.
Windows ARM64 needs the "MSVC ARM64 build tools" from the Visual Studio
Installer. macOS binaries can only be built on a Mac (use build.sh there).
Works in Windows PowerShell 5.1 and PowerShell 7.
#>
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

$Name = 'pfae-clean'
$Version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$HostTarget = ((rustc -vV) | Where-Object { $_ -like 'host: *' }) -replace '^host: ', ''
$Dist = 'dist'
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

function Write-Step([string]$Msg) { Write-Host "==> $Msg" -ForegroundColor Blue }

# Run a native command and stop the script if it fails. (A plain function
# with $args, so arguments like --release reach the command untouched.)
function Invoke-Checked {
    $Exe = $args[0]
    $Rest = @($args | Select-Object -Skip 1)
    & $Exe @Rest | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "failed (exit $LASTEXITCODE): $Exe $($Rest -join ' ')" }
}

function Test-Command([string]$Cmd) { [bool](Get-Command $Cmd -ErrorAction SilentlyContinue) }

function Install-Target([string]$Target) {
    if (-not (Test-Command rustup)) { return }
    if ((rustup target list --installed) -notcontains $Target) {
        Write-Step "Installing Rust target $Target"
        Invoke-Checked rustup target add $Target
    }
}

# Build one target, copy the binary into dist\ and return its path.
function Build-Target([string]$Target) {
    if ($Target -like '*apple-darwin*' -or $Target -eq 'mac-universal') {
        throw "$Target can only be built on macOS (use build.sh there)"
    }
    $ext = if ($Target -like '*windows*') { '.exe' } else { '' }
    if ($Target -eq $HostTarget) {
        Invoke-Checked cargo build --release --target $Target
    } else {
        Install-Target $Target
        if ($Target -notlike '*windows-msvc*' -and (Test-Command cargo-zigbuild) -and (Test-Command zig)) {
            Invoke-Checked cargo zigbuild --release --target $Target
        } else {
            Invoke-Checked cargo build --release --target $Target
        }
    }
    $out = Join-Path $Dist "$Name-$Version-$Target$ext"
    Copy-Item -LiteralPath "target\$Target\release\$Name$ext" -Destination $out -Force
    return $out
}

if ($env:SKIP_TESTS -ne '1') {
    Write-Step 'Running tests'
    Invoke-Checked cargo test --release --quiet
}

$targets = @($args)
if ($targets.Count -eq 0) { $targets = @($HostTarget) }

foreach ($t in $targets) {
    Write-Step "Building $t"
    $out = Build-Target $t
    Write-Step "Built $out"
}

Get-ChildItem -LiteralPath $Dist | Format-Table Name, @{ n = 'Size'; e = { '{0:N1} MB' -f ($_.Length / 1MB) } } -AutoSize
