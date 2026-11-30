# Build a Windows x64 installer. No JRE or offline WebView2 is bundled.
[CmdletBinding()]
param(
    [string]$RuntimeDirectory,
    [string]$OutputDirectory,
    [string]$PerlDirectory,
    [switch]$Build
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
if ($Build) {
    # cc/openssl-sys track VCINSTALLDIR and VSCMD_ARG_TGT_ARCH in Cargo's
    # fingerprints. Always use the same x64 VS environment, including when
    # invoked from an ordinary PowerShell window.
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $vsRoot = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vsRoot) { throw 'Visual Studio x64 C++ build tools are required.' }
    & (Join-Path $vsRoot 'Common7/Tools/Launch-VsDevShell.ps1') -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Host
    if ($PerlDirectory) { $env:PATH = (Resolve-Path -LiteralPath $PerlDirectory).Path + ';' + $env:PATH }
    if (-not (Get-Command perl -ErrorAction SilentlyContinue)) { throw 'Perl is required for OpenSSL. Set -PerlDirectory or add Perl to PATH.' }
}
if (-not $RuntimeDirectory) { $RuntimeDirectory = Join-Path $repoRoot 'target/custom-runtime/windows-x64' }
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $repoRoot 'target/custom-runtime/windows-minimal' }
$runtimeRoot = (Resolve-Path -LiteralPath $RuntimeDirectory).Path
$outputRoot = [IO.Path]::GetFullPath($OutputDirectory)
& (Join-Path $PSScriptRoot 'prepare-windows-runtime.ps1') -VerifyOnly -OutputDirectory $runtimeRoot
# Reuse this directory: unchanged payloads must retain both path and timestamp.

function Write-JsonFile($Value, [string]$Path) {
    $json = ($Value | ConvertTo-Json -Depth 15) + "`n"
    if ((Test-Path -LiteralPath $Path) -and [IO.File]::ReadAllText($Path) -ceq $json) { return }
    [IO.File]::WriteAllText($Path, $json, [Text.UTF8Encoding]::new($false))
}
function Get-FileDigest([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$bundleId = 'net.sourceforge.jtds_jtds_1.3.1'
$coordinate = 'net.sourceforge.jtds:jtds:1.3.1'
$stage = Join-Path $outputRoot ('staging-' + [Guid]::NewGuid().ToString('N'))
$jdbcDir = Join-Path $stage 'jdbc'
$mavenDir = Join-Path $jdbcDir "maven/$bundleId"
New-Item -ItemType Directory -Path (Join-Path $mavenDir 'jars'), (Join-Path $jdbcDir 'notices') -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $runtimeRoot 'jdbc-plugin.zip') -Destination (Join-Path $jdbcDir 'plugin.zip')
Copy-Item -LiteralPath (Join-Path $runtimeRoot 'drivers/jtds-1.3.1.jar') -Destination (Join-Path $mavenDir 'jars')
foreach ($notice in @('jtds-1.3.1-sources.jar', 'jtds-LGPL-2.1.txt')) {
    Copy-Item -LiteralPath (Join-Path $runtimeRoot "notices/$notice") -Destination (Join-Path $jdbcDir 'notices')
}
$driverJar = Get-Item -LiteralPath (Join-Path $mavenDir 'jars/jtds-1.3.1.jar')
Write-JsonFile ([ordered]@{
    id = $bundleId
    coordinate = $coordinate
    scope = 'runtime'
    repositories = @('https://repo.maven.apache.org/maven2/')
    installed_at = ''
    path = ''
    artifacts = @([ordered]@{
        group_id = 'net.sourceforge.jtds'
        artifact_id = 'jtds'
        version = '1.3.1'
        classifier = ''
        extension = 'jar'
        file_name = $driverJar.Name
        path = ''
        size = $driverJar.Length
        sha256 = Get-FileDigest $driverJar.FullName
    })
}) (Join-Path $mavenDir 'manifest.json')
Write-JsonFile ([ordered]@{
    format_version = 1
    bundles = @([ordered]@{
        coordinate = $coordinate
        license = 'LGPL-2.1-or-later'
        sources = 'jdbc/notices/jtds-1.3.1-sources.jar'
        license_file = 'jdbc/notices/jtds-LGPL-2.1.txt'
    })
}) (Join-Path $jdbcDir 'third-party-notices.json')
Write-JsonFile ([ordered]@{
    format_version = 1
    plugin_entry = 'jdbc/plugin.zip'
    third_party_entry = 'jdbc/third-party-notices.json'
    bundles = @([ordered]@{ id = $bundleId; coordinate = $coordinate })
}) (Join-Path $jdbcDir 'offline-manifest.json')

$resourceRoot = Join-Path $repoRoot 'target/custom-runtime/windows-minimal-resources'
New-Item -ItemType Directory -Path $resourceRoot -Force | Out-Null
$payload = Join-Path $resourceRoot 'jdbc-offline.zip'
Add-Type -AssemblyName System.IO.Compression.FileSystem
# ZIP timestamps are metadata, not runtime inputs. Normalize them so identical
# inputs produce identical bytes even when the staging files were rewritten.
$temporaryPayload = Join-Path $resourceRoot ([IO.Path]::GetRandomFileName())
try {
    $archive = [IO.Compression.ZipFile]::Open($temporaryPayload, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in (Get-ChildItem -LiteralPath $stage -File -Recurse | Sort-Object FullName)) {
            $entryName = $file.FullName.Substring($stage.Length + 1).Replace('\', '/')
            $entry = $archive.CreateEntry($entryName)
            $entry.LastWriteTime = [DateTimeOffset]::new(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
            $inputStream = [IO.File]::OpenRead($file.FullName)
            try {
                $outputStream = $entry.Open()
                try { $inputStream.CopyTo($outputStream) } finally { $outputStream.Dispose() }
            } finally { $inputStream.Dispose() }
        }
    } finally { $archive.Dispose() }
    if (-not (Test-Path -LiteralPath $payload) -or (Get-FileDigest $temporaryPayload) -ne (Get-FileDigest $payload)) {
        Copy-Item -LiteralPath $temporaryPayload -Destination $payload -Force
    }
} finally { Remove-Item -LiteralPath $temporaryPayload -ErrorAction SilentlyContinue }
$prepared = Get-Content -LiteralPath (Join-Path $runtimeRoot 'runtime-manifest.json') -Raw | ConvertFrom-Json
$pluginPrefix = "jdbc/dbx-jdbc-plugin-$($prepared.jdbcPluginVersion)/"
$installedFiles = @($prepared.files | Where-Object { $_.path.StartsWith($pluginPrefix) } | ForEach-Object {
    [ordered]@{ path = 'jdbc/' + $_.path.Substring($pluginPrefix.Length); sha256 = $_.sha256 }
})
$installedFiles += [ordered]@{
    path = "jdbc/drivers/maven/$bundleId/jars/jtds-1.3.1.jar"
    sha256 = Get-FileDigest $driverJar.FullName
}
Write-JsonFile ([ordered]@{
    formatVersion = 1
    payloadSha256 = Get-FileDigest $payload
    sourceCommit = $prepared.sourceCommit
    installedFiles = $installedFiles
}) (Join-Path $resourceRoot 'runtime.json')
$resources = [ordered]@{}
$resources[$payload.Replace('\', '/')] = 'custom-jdbc/jdbc-offline.zip'
$resources[(Join-Path $resourceRoot 'runtime.json').Replace('\', '/')] = 'custom-jdbc/runtime.json'
$config = Join-Path $outputRoot 'tauri-minimal.conf.json'
Write-JsonFile ([ordered]@{
    build = @{ beforeBuildCommand = 'node scripts/build-desktop-preserve.mjs' }
    bundle = [ordered]@{
        createUpdaterArtifacts = $false
        resources = $resources
        windows = [ordered]@{ webviewInstallMode = [ordered]@{ type = 'downloadBootstrapper'; silent = $true } }
    }
}) $config
Write-Host "Minimal JDBC payload: $([math]::Round((Get-Item $payload).Length / 1MB, 1)) MiB"
Write-Host "Tauri configuration: $config"

# Only remove this invocation's generated staging directory.
if (-not ([IO.Path]::GetFullPath($stage)).StartsWith($outputRoot.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Staging directory escaped the output directory.'
}
Remove-Item -LiteralPath $stage -Recurse -Force

if ($Build) {
    Push-Location $repoRoot
    try {
        $buildArguments = @('exec', 'tauri', 'build', '--bundles', 'nsis', '--config', $config)
        if ($VerbosePreference -eq 'Continue') { $buildArguments += '-vv' }
        & pnpm @buildArguments
        if ($LASTEXITCODE -ne 0) { throw "Tauri build failed ($LASTEXITCODE)" }
    } finally { Pop-Location }
}
