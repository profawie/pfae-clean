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

  $env:SKIP_BUILD = 1       use what is already in dist\
  $env:DRY_RUN = 1          check access and show what would change, without
                            changing anything
  $env:GITHUB_TOKEN = '...' use this token instead of git's credentials

Talks to the GitHub REST API directly and does not use gh, so the account
gh is logged in to does not matter. The token comes from GITHUB_TOKEN, or
else from git's credential helper for github.com (the same account that
`git push` uses). The token is never printed.

Needs: the current commit pushed, and push access to the repository.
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

# Ask git's credential helper for the github.com password (a token).
# Written to stdin by hand: piping text to a native command in Windows
# PowerShell can mangle it (encoding, CRLF).
function Get-GitToken {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = 'git'
    $psi.Arguments = 'credential fill'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    # Process.Start writes a UTF-8 BOM to stdin when the console input
    # encoding is UTF-8, and git then sees no 'protocol' key. Use a
    # BOM-less encoding while starting git.
    $oldEnc = [Console]::InputEncoding
    try { [Console]::InputEncoding = New-Object System.Text.UTF8Encoding $false } catch {}
    try { $p = [System.Diagnostics.Process]::Start($psi) }
    finally { try { [Console]::InputEncoding = $oldEnc } catch {} }
    $p.StandardInput.NewLine = "`n"
    $p.StandardInput.WriteLine('protocol=https')
    $p.StandardInput.WriteLine('host=github.com')
    $p.StandardInput.WriteLine('')
    $p.StandardInput.Close()
    $out = $p.StandardOutput.ReadToEnd()
    $null = $p.StandardError.ReadToEnd()
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { return $null }
    foreach ($line in $out -split "`n") {
        if ($line.StartsWith('password=')) { return $line.Substring(9).Trim() }
    }
    return $null
}

# Call the GitHub API. Returns $null on 404 when -AllowNotFound is given.
function Invoke-GitHub {
    param(
        [string]$Method = 'GET',
        [string]$Uri,
        $Body,
        [string]$InFile,
        [switch]$AllowNotFound
    )
    if (-not $Uri.StartsWith('https://')) { $Uri = "$Api$Uri" }
    $p = @{ Method = $Method; Uri = $Uri; Headers = $Headers; UseBasicParsing = $true }
    if ($null -ne $Body) {
        $p.Body = [System.Text.Encoding]::UTF8.GetBytes(($Body | ConvertTo-Json -Compress))
        $p.ContentType = 'application/json'
    }
    if ($InFile) { $p.InFile = $InFile; $p.ContentType = 'application/octet-stream' }
    try {
        return Invoke-RestMethod @p
    } catch {
        $status = 0
        if ($_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
        if ($AllowNotFound -and $status -eq 404) { return $null }
        $detail = $_.ErrorDetails.Message
        if (-not $detail) { $detail = $_.Exception.Message }
        Stop-WithError "GitHub API $Method $Uri failed (HTTP $status): $detail"
    }
}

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

# Repository from the origin URL (https or ssh form).
$Origin = (git remote get-url origin).Trim()
if ($Origin -notmatch 'github\.com[:/]([^/]+)/(.+?)(\.git)?/?$') { Stop-WithError "origin is not a GitHub repository: $Origin" }
$Repo = "$($Matches[1])/$($Matches[2])"
$Api = "https://api.github.com/repos/$Repo"

$Token = $env:GITHUB_TOKEN
if (-not $Token) { $Token = Get-GitToken }
if (-not $Token) { Stop-WithError 'no GitHub token: set $env:GITHUB_TOKEN or sign in to github.com with git (git push once)' }
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$Headers = @{
    Authorization          = "Bearer $Token"
    Accept                 = 'application/vnd.github+json'
    'X-GitHub-Api-Version' = '2022-11-28'
    'User-Agent'           = "$Name-release"
}

$info = Invoke-GitHub -Uri ''
if (-not $info.permissions.push) { Stop-WithError "the token for github.com has no push access to $Repo" }

$release = Invoke-GitHub -Uri "/releases/tags/$Tag" -AllowNotFound
if ($DryRun) {
    # Everything above only reads; show what would change and stop.
    if ($release) { Write-Step "DRY_RUN: release $Tag exists on ${Repo}: $($release.html_url)" }
    else { Write-Host "+ create release $Tag on $Repo at $Short (generated notes)" }
    foreach ($a in $assets) {
        $n = Split-Path $a -Leaf
        if ($release -and ($release.assets | Where-Object { $_.name -eq $n })) { Write-Host "+ delete old asset $n" }
        Write-Host "+ upload $a"
    }
    exit 0
}
if ($release) {
    Write-Step "Release $Tag exists, uploading assets"
} else {
    Write-Step "Creating release $Tag"
    $release = Invoke-GitHub -Method POST -Uri '/releases' -Body @{
        tag_name               = $Tag
        target_commitish       = $Commit
        name                   = "$Name $Version"
        generate_release_notes = $true
    }
}

$UploadBase = $release.upload_url -replace '\{.*\}$', ''
foreach ($a in $assets) {
    $n = Split-Path $a -Leaf
    foreach ($old in @($release.assets | Where-Object { $_.name -eq $n })) {
        Invoke-GitHub -Method DELETE -Uri "/releases/assets/$($old.id)" | Out-Null
    }
    Write-Host "    uploading $n"
    $null = Invoke-GitHub -Method POST -Uri "$UploadBase`?name=$([Uri]::EscapeDataString($n))" -InFile (Join-Path $PSScriptRoot $a)
}

Write-Host $release.html_url
