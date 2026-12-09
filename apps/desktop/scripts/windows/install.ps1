# Build and deliver the current checkout to the current user's x64 Windows installation.
$ErrorActionPreference = 'Stop'
$desktop = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).ProviderPath
$version = (Get-Content -Raw -LiteralPath (Join-Path $desktop 'package.json') | ConvertFrom-Json).version
$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Twigchat'
$targetDir = Join-Path $desktop 'src-tauri\target'
$bundles = Join-Path $targetDir 'release\bundle\nsis'

function Close-InstalledWindow($process) {
    # MainWindowHandle can point to Tao's helper. Send WM_CLOSE to the identified app window.
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class TwigchatInstallWindow {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string windowClass, string title);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@
    $window = [TwigchatInstallWindow]::FindWindow('Tauri Window', 'Twigchat')
    $owner = 0
    $null = [TwigchatInstallWindow]::GetWindowThreadProcessId($window, [ref]$owner)
    if ($process.HasExited) { return }
    if ($owner -ne $process.Id -or
        -not [TwigchatInstallWindow]::PostMessage($window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) -or
        -not $process.WaitForExit(15000)) {
        throw 'Twigchat could not close normally. Close its window and run the update again.'
    }
}

$lock = [Threading.Mutex]::new($false, 'Local\TwigchatLocalInstall')
try {
    try { $acquired = $lock.WaitOne(0) } catch [Threading.AbandonedMutexException] { $acquired = $true }
    if (-not $acquired) { throw 'Another Twigchat update is already running.' }

    $installedDir = $null
    if (Test-Path -LiteralPath $registration) {
        $before = Get-ItemProperty -LiteralPath $registration
        if ([version]$before.DisplayVersion -gt [version]$version) {
            throw "Installed Twigchat $($before.DisplayVersion) is newer than checkout $version."
        }
        $installedDir = $before.InstallLocation.Trim('"')
        if (-not [IO.Path]::IsPathRooted($installedDir)) { throw 'Invalid registered installation path.' }
    }

    Push-Location -LiteralPath $desktop
    $previousTarget = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_TARGET_DIR = $targetDir
        & pnpm.cmd run build:windows
        if ($LASTEXITCODE -ne 0) { throw "Windows build failed with exit code $LASTEXITCODE." }
    } finally {
        $env:CARGO_TARGET_DIR = $previousTarget
        Pop-Location
    }

    $installer = Get-Item -LiteralPath (Join-Path $bundles "Twigchat_${version}_x64-setup.exe")
    if ($installer.VersionInfo.ProductVersion -ne $version) { throw 'Installer version differs from the checkout.' }

    $arguments = '/S'
    $restart = $false
    if ($installedDir) {
        $exe = Join-Path $installedDir 'twigchat.exe'
        $running = Get-Process -Name twigchat -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
        if ($running) {
            Close-InstalledWindow $running
            $restart = $true
        }
        # NSIS expects the install directory last, with no quotes even when it contains spaces.
        $arguments = "/S /UPDATE /D=$installedDir"
    }

    try {
        $setup = Start-Process -FilePath $installer.FullName -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
        if ($setup.ExitCode -ne 0) { throw "Twigchat setup returned $($setup.ExitCode)." }

        $after = Get-ItemProperty -LiteralPath $registration
        $location = $after.InstallLocation.Trim('"')
        if ($installedDir -and $location -ne $installedDir) { throw 'Setup changed the installation directory.' }
        $installed = Get-Item -LiteralPath (Join-Path $location 'twigchat.exe')
        if ($after.DisplayVersion -ne $version -or $installed.VersionInfo.ProductVersion -ne $version) {
            throw 'The installed executable or its Windows registration has the wrong version.'
        }
        Write-Output "Installed Twigchat $version at $($installed.FullName)"
    } finally {
        if ($restart -and (Test-Path -LiteralPath $exe -PathType Leaf)) {
            Start-Process -FilePath $exe -WindowStyle Hidden
        }
    }

    foreach ($file in Get-ChildItem -LiteralPath $bundles -File -Filter 'Twigchat_*_x64-setup.exe') {
        if ($file.Name -match '^Twigchat_(\d+\.\d+\.\d+)_x64-setup\.exe$' -and [version]$Matches[1] -lt [version]$version) {
            Remove-Item -LiteralPath $file.FullName
            Write-Output "Removed old installer $($file.Name)"
        }
    }
} finally {
    if ($acquired) { $lock.ReleaseMutex() }
    $lock.Dispose()
}
