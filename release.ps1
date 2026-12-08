<#
.SYNOPSIS
Build and publish a GitHub release with the binaries from dist\ (Windows
version of release.sh).

.DESCRIPTION
  .\release.ps1                  build for this machine, release v<version>
  .\release.ps1 <target>...      any build.ps1 arguments are passed through

The tag is v<version> from Cargo.toml (e.g. v0.1.0), created on GitHub at
the current commit. If the release already exists (for example made by
release.sh on a Mac), the files are uploaded to it and replace assets with
the same name.

  $env:SKIP_BUILD = 1   use what is already in dist\
  $env:DRY_RUN = 1      print the gh commands instead of running them

Needs: gh (logged in, `gh auth status`), the current commit pushed.
#>
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

$Name = 'pfae-clean'
$Version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$Tag = "v$Version"
$Dist = 'dist'
$DryRun = $env:DRY_RUN -eq '1'

function Write-Step([string]$Msg) { Write-Host "==> $Msg" -ForegroundColor Blue }
function Stop-WithError([string]$Msg) { Write-Host "error: $Msg" -ForegroundColor Red; exit 1 }

# Run a native command quietly; return $true if it exited 0.
# (Plain functions with $args, so arguments like --clobber reach the command.)
function Test-Native {
    $Exe = $args[0]
    $Rest = @($args | Select-Object -Skip 1)
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { & $Exe @Rest 2>&1 | Out-Null } finally { $ErrorActionPreference = $old }
    return $LASTEXITCODE -eq 0
}

# Run a native command (or print it when DRY_RUN=1); stop if it fails.
function Invoke-Release {
    $Exe = $args[0]
    $Rest = @($args | Select-Object -Skip 1)
    if ($DryRun) { Write-Host "+ $Exe $($Rest -join ' ')"; return }
    & $Exe @Rest
    if ($LASTEXITCODE -ne 0) { Stop-WithError "failed (exit $LASTEXITCODE): $Exe $($Rest -join ' ')" }
}

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Stop-WithError 'gh (GitHub CLI) is not installed: winget install GitHub.cli' }
if (-not (Test-Native gh auth status)) { Stop-WithError 'gh is not logged in; run: gh auth login' }

$Commit = (git rev-parse HEAD).Trim()
$Short = $Commit.Substring(0, 7)
if (git status --porcelain --untracked-files=no) { Stop-WithError 'uncommitted changes; commit them first' }
if (-not (Test-Native git fetch --quiet origin)) { Stop-WithError 'git fetch origin failed' }
if (-not (git branch -r --contains $Commit)) { Stop-WithError "commit $Short is not pushed; run: git push" }

if ($env:SKIP_BUILD -ne '1') {
    & (Join-Path $PSScriptRoot 'build.ps1') @args
    if (-not $?) { Stop-WithError 'build failed' }
}

# One checksum file per binary so people can verify downloads. Same format
# as `shasum -a 256` (lowercase hash, two spaces, file name, LF).
$assets = @()
$utf8 = New-Object System.Text.UTF8Encoding $false
foreach ($f in Get-ChildItem -LiteralPath $Dist -File -Filter "$Name-$Version-*") {
    if ($f.Name -like '*.sha256') { continue }
    $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $sum = "$($f.FullName).sha256"
    [System.IO.File]::WriteAllText($sum, "$hash  $($f.Name)`n", $utf8)
    $assets += "$Dist/$($f.Name)", "$Dist/$($f.Name).sha256"
}
if ($assets.Count -eq 0) { Stop-WithError "nothing in $Dist\ for version $Version" }

Write-Step "Release $Tag at $Short with:"
$assets | ForEach-Object { Write-Host "    $_" }

if (Test-Native gh release view $Tag) {
    Write-Step "Release $Tag exists, uploading assets"
    Invoke-Release gh release upload $Tag @assets --clobber
} else {
    Write-Step "Creating release $Tag"
    Invoke-Release gh release create $Tag @assets --target $Commit --title "$Name $Version" --generate-notes
}

if (-not $DryRun) { gh release view $Tag --json url --jq .url }
