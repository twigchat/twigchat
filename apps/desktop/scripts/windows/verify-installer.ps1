param(
    [Parameter(Mandatory)][string] $PreviousInstaller,
    [Parameter(Mandatory)][string] $Installer
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

$previous = Get-Item -LiteralPath $PreviousInstaller
$current = Get-Item -LiteralPath $Installer
if ([version]$previous.VersionInfo.ProductVersion -ge [version]$current.VersionInfo.ProductVersion) {
    throw 'The first installer must have an older version.'
}

$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Twigchat'
$publisherKey = 'HKCU:\Software\Twigchat'
$existingPublisher = Test-Path -LiteralPath $publisherKey
$locationKey = 'HKCU:\Software\Twigchat\Twigchat'
if ((Test-Path -LiteralPath $registration) -or (Test-Path -LiteralPath $locationKey) -or
    (Get-Process -Name twigchat -ErrorAction SilentlyContinue)) {
    throw 'Run this check in a Windows profile with no installed or running Twigchat.'
}

$run = [guid]::NewGuid().ToString('N')
$tempParent = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $tempParent "twigchat-install-$run"
$bin = Join-Path $root 'app'
$exe = Join-Path $bin 'twigchat.exe'
$dataParent = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'dev.twigchat.desktop\acceptance'
$data = Join-Path $dataParent $run
$saved = Join-Path $data 'joined-channels.json'
$browserData = $env:WEBVIEW2_USER_DATA_FOLDER

function Install-PackageVersion($package, $arguments) {
    $setup = Start-Process -FilePath $package.FullName -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Installer returned $($setup.ExitCode)." }

    $entry = Get-ItemProperty -LiteralPath $registration
    if ($entry.InstallLocation.Trim('"') -ne $bin -or $entry.DisplayVersion -ne $package.VersionInfo.ProductVersion) {
        throw 'Windows did not register the expected installation path and version.'
    }
    if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $entry.DisplayVersion) {
        throw 'The installed executable version differs from its registration.'
    }
    Write-Output "Installed $($entry.DisplayVersion) in the test directory."
}

function Confirm-InstalledView([string] $controlName) {
    $process = Start-Process -FilePath $exe -ArgumentList "--acceptance-run $run" -WindowStyle Hidden -PassThru
    $condition = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $controlName)
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    try {
        while ([DateTime]::UtcNow -lt $deadline) {
            $process.Refresh()
            if ($process.HasExited) { throw "Installed Twigchat exited with $($process.ExitCode)." }
            if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
                $window = [Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
                if ($window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)) {
                    Write-Output "Installed Twigchat displayed '$controlName'."
                    return
                }
            }
            Start-Sleep -Milliseconds 250
        }
        throw "Timed out waiting for '$controlName' in installed Twigchat."
    } finally {
        if (-not $process.HasExited) {
            $null = $process.CloseMainWindow()
            if (-not $process.WaitForExit(5000)) { $process.Kill(); $process.WaitForExit() }
        }
        $process.Dispose()
    }
}

try {
    $null = New-Item -Path $root -ItemType Directory
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root 'webview'
    Install-PackageVersion $previous "/S /NS /D=$bin"
    Confirm-InstalledView 'Open Home'

    # Replay a saved membership so this installer check works without a Twitch session or network.
    $null = [IO.Directory]::CreateDirectory($data)
    $channel = @{ id = '51'; login = 'ol_web'; displayName = 'ol_web'; avatarUrl = ''; membershipId = $run }
    ConvertTo-Json -InputObject @($channel) | Set-Content -LiteralPath $saved -Encoding Ascii
    Confirm-InstalledView 'Open ol_web chat'
    $before = (Get-FileHash -LiteralPath $exe).Hash

    # Let setup find the previous install location from Windows, as it does for a viewer.
    Install-PackageVersion $current '/S /NS'
    if ((Get-FileHash -LiteralPath $exe).Hash -eq $before) { throw 'Upgrade kept the old executable.' }
    Confirm-InstalledView 'Open ol_web chat'
    if ((Get-Content -Raw -LiteralPath $saved | ConvertFrom-Json).membershipId -ne $run) {
        throw 'The original channel membership did not survive the upgrade.'
    }
} finally {
    $env:WEBVIEW2_USER_DATA_FOLDER = $browserData
    $uninstaller = Join-Path $bin 'uninstall.exe'
    if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
        $result = Start-Process -FilePath $uninstaller -ArgumentList '/S /UPDATE' -WindowStyle Hidden -Wait -PassThru
        if ($result.ExitCode -ne 0 -or (Test-Path -LiteralPath $registration)) { throw 'Test uninstall failed.' }
    }
    # NSIS remembers the install location after uninstall. Only erase our own remembered directory.
    if ((Test-Path -LiteralPath $locationKey) -and (Get-Item -LiteralPath $locationKey).GetValue('') -eq $bin) {
        Remove-Item -LiteralPath $locationKey
    }
    if (-not $existingPublisher -and (Test-Path -LiteralPath $publisherKey)) {
        $publisher = Get-Item -LiteralPath $publisherKey
        if ($publisher.SubKeyCount -eq 0 -and $publisher.ValueCount -eq 0) { Remove-Item -LiteralPath $publisherKey }
    }
    foreach ($path in @($root, $data)) {
        if (-not (Test-Path -LiteralPath $path)) { continue }
        $resolved = (Resolve-Path -LiteralPath $path).ProviderPath
        if ($resolved -ne (Join-Path $tempParent "twigchat-install-$run") -and $resolved -ne (Join-Path $dataParent $run)) {
            throw "Unexpected test cleanup path: $resolved"
        }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
