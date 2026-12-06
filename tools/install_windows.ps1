param([Parameter(Mandatory)][string]$PackageDirectory)
$ErrorActionPreference = 'Stop'

$source = (Resolve-Path -LiteralPath $PackageDirectory).Path
$files = @('GlyphHome.exe', 'Glyph.exe', 'LICENSE', 'THIRD-PARTY-LICENSES.txt')
if ([IO.File]::Exists((Join-Path $source 'NOTICE'))) { $files += 'NOTICE' }
$hashes = @{}
foreach ($name in $files) {
    $hashes[$name] = (Get-FileHash -LiteralPath (Join-Path $source $name) -Algorithm SHA256).Hash
}
$digest = [Security.Cryptography.SHA256]::Create()
try {
    $manifest = ($files | ForEach-Object { $hashes[$_] }) -join [char]10
    $version = [BitConverter]::ToString($digest.ComputeHash([Text.Encoding]::UTF8.GetBytes($manifest))).Replace('-', '').Substring(0, 20).ToLowerInvariant()
} finally { $digest.Dispose() }

$root = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs/Glyph'
$release = [IO.Directory]::CreateDirectory((Join-Path $root "releases/$version")).FullName
# Finish and verify the complete pair before publishing its shortcut.
foreach ($name in $files) {
    $destination = Join-Path $release $name
    if (-not [IO.File]::Exists($destination)) {
        $stage = Join-Path $release ('.glyph-' + [Guid]::NewGuid().ToString('N') + '.tmp')
        try {
            [IO.File]::Copy((Join-Path $source $name), $stage)
            if ((Get-FileHash -LiteralPath $stage).Hash -ne $hashes[$name]) { throw "Incomplete copy of $name" }
            try { [IO.File]::Move($stage, $destination) }
            catch [IO.IOException] { if (-not [IO.File]::Exists($destination)) { throw } }
        } finally { if ([IO.File]::Exists($stage)) { [IO.File]::Delete($stage) } }
    }
    if ((Get-FileHash -LiteralPath $destination).Hash -ne $hashes[$name]) { throw "Invalid installed file $name" }
}

$desktop = [Environment]::GetFolderPath('DesktopDirectory')
$link = Join-Path $desktop 'Glyph.lnk'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($link)
if ([IO.File]::Exists($link) -and $shortcut.TargetPath -and
    -not [IO.Path]::GetFullPath($shortcut.TargetPath).StartsWith(($root + '\'), [StringComparison]::OrdinalIgnoreCase)) {
    throw "The existing Glyph shortcut points to a different installation: $($shortcut.TargetPath)"
}
$homeExe = Join-Path $release 'GlyphHome.exe'
$shortcut.TargetPath = $homeExe
$shortcut.Arguments = ''
$shortcut.WorkingDirectory = $release
$shortcut.IconLocation = "$homeExe,0"
$shortcut.Description = 'Glyph — Documents at native speed.'
$shortcut.Save()
$verified = $shell.CreateShortcut($link)
if ($verified.TargetPath -ine $homeExe -or $verified.IconLocation -notlike "*GlyphHome.exe,0") {
    throw 'Could not verify the Glyph shortcut'
}
[pscustomobject]@{ Shortcut=$link; Target=$homeExe; Editor=(Join-Path $release 'Glyph.exe'); Version=$version } | ConvertTo-Json -Compress
