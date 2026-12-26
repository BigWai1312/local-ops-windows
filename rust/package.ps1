param([switch]$Isolated, [string]$IsccPath=$env:INNO_SETUP_COMPILER)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$previous = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C','target-feature=+crt-static',"--remap-path-prefix=$HOME=/home","--remap-path-prefix=$PSScriptRoot=/src") -join [char]31
    cargo build --locked --release
    if ($LASTEXITCODE) { throw "cargo build failed" }
    $out = if ($Isolated) { '../tmp/lite-test' } else { '../dist/lite' }
    $out = (New-Item -ItemType Directory -Force $out).FullName
    $payload = (New-Item -ItemType Directory -Force ../build/lite-payload).FullName
    $names = @('local-ops-lite.exe','LICENSE','NOTICE.md','README.md','dependencies.txt','COPYRIGHT-library.html')
    if (Get-ChildItem -Force $payload | Where-Object { $_.PSIsContainer -or $_.Name -notin $names }) {throw 'Unexpected payload file'}
    Copy-Item ../build/rust/release/local-ops-lite.exe,../LICENSE,../NOTICE.md,README.md -Destination $payload
    Copy-Item (Join-Path (rustc --print sysroot) 'share/doc/rust/COPYRIGHT-library.html') -Destination $payload
    $metadata = cargo metadata --locked --offline --format-version=1 | ConvertFrom-Json
    if ($LASTEXITCODE) {throw 'Missing dependency metadata'}
    $notices = foreach ($package in $metadata.packages) {
        if (!$package.source) {continue}
        "$($package.name) $($package.version)"
        $folder = Split-Path $package.manifest_path
        Get-Content -Raw (Join-Path $folder 'LICENSE-MIT')
        if ($package.license -match 'Unicode') {Get-Content -Raw (Join-Path $folder 'LICENSE-UNICODE')}
    }
    Set-Content "$payload/dependencies.txt" $notices -Encoding utf8
    foreach ($name in $names) {
        $bytes=[IO.File]::ReadAllBytes("$payload/$name")
        foreach ($enc in @([Text.Encoding]::UTF8,[Text.Encoding]::Unicode)) {
            $text=$enc.GetString($bytes)
            if ($text.Contains((Split-Path $HOME -Leaf),[StringComparison]::OrdinalIgnoreCase) -or $text.Contains($PSScriptRoot)) {throw "Local path in $name"}
        }
    }
    if (!$IsccPath) { $IsccPath = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source }
    if (!$IsccPath) {
        $IsccPath = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup *_is1','HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup *_is1','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup *_is1' -ErrorAction SilentlyContinue |
            Where-Object InstallLocation | ForEach-Object { Join-Path $_.InstallLocation 'ISCC.exe' } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    }
    if (!$IsccPath) {throw 'Inno Setup not found. Pass -IsccPath.'}
    $version = ($metadata.packages | Where-Object name -eq 'local-ops-lite').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') {throw 'Unexpected version'}
    $options = @('/Qp',"/DOutput=$out","/DLiteVersion=$version")
    if ($Isolated) {$options+='/DIsolated'}
    & $IsccPath @options lite.iss
    if ($LASTEXITCODE) {throw 'Setup compilation failed'}
    if (!$Isolated) {
        Compress-Archive -Force -Path "$payload/*" -DestinationPath "$out/LocalOpsLite-portable.zip"
        foreach ($file in 'LocalOpsLite-Setup.exe','LocalOpsLite-portable.zip') {
            $hash = (Get-FileHash "$out/$file").Hash.ToLowerInvariant()
            Set-Content "$out/$file.sha256" "$hash  $file" -Encoding ascii
        }
    }
    Get-ChildItem $out -File | Select-Object Name,Length
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS=$previous
    Pop-Location
}
