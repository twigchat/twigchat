param([Parameter(Mandatory)][string] $Executable)

$ErrorActionPreference = 'Stop'
$exe = (Get-Item -LiteralPath $Executable).FullName
if (Get-Process -Name twigchat -ErrorAction SilentlyContinue) {
    throw 'Close Twigchat before running the two-monitor check.'
}

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WindowPlacementCheck {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")]
    public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string windowClass, string title);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window, out int owner);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    private struct Point { public int X, Y; }
    private delegate bool EachChild(IntPtr handle, IntPtr state);
    [DllImport("user32.dll")]
    private static extern bool EnumChildWindows(IntPtr parent, EachChild action, IntPtr state);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassName(IntPtr window, StringBuilder text, int length);
    [DllImport("user32.dll")]
    private static extern bool ScreenToClient(IntPtr window, ref Point point);
    public static bool OpenChannelMenu(IntPtr window, int x, int y) {
        IntPtr renderer = IntPtr.Zero;
        EnumChildWindows(window, delegate(IntPtr child, IntPtr state) {
            var name = new StringBuilder(100);
            GetClassName(child, name, name.Capacity);
            Rect bounds;
            if (name.ToString() == "Chrome_RenderWidgetHostHWND" && GetWindowRect(child, out bounds)
                && x >= bounds.Left && x < bounds.Right && y >= bounds.Top && y < bounds.Bottom) renderer = child;
            return true;
        }, IntPtr.Zero);
        var point = new Point { X = x, Y = y };
        if (renderer == IntPtr.Zero || !ScreenToClient(renderer, ref point)) return false;
        var coords = new IntPtr((point.Y << 16) | (point.X & 65535));
        return PostMessage(renderer, 0x0204, new IntPtr(2), coords) && PostMessage(renderer, 0x0205, IntPtr.Zero, coords);
    }
}
'@
$null = [WindowPlacementCheck]::SetThreadDpiAwarenessContext([IntPtr](-4))
$secondary = [System.Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary } | Select-Object -First 1
if (-not $secondary) { throw 'Connect a second display for this check.' }
$run = [guid]::NewGuid().ToString('N')
$dataParent = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'dev.twigchat.desktop\acceptance'
$data = Join-Path $dataParent $run
$previousBrowserData = $env:WEBVIEW2_USER_DATA_FOLDER
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $data 'webview'

function Wait-ForWindow($app) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    $homeButton = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Open Home')
    do {
        $app.Refresh()
        if ($app.HasExited) { throw "Twigchat exited with $($app.ExitCode)." }
        $candidate = [WindowPlacementCheck]::FindWindow('Tauri Window', 'Twigchat')
        $owner = 0
        $null = [WindowPlacementCheck]::GetWindowThreadProcessId($candidate, [ref]$owner)
        if ($owner -eq $app.Id) {
            $window = [Windows.Automation.AutomationElement]::FromHandle($candidate)
            if ($window.FindFirst([Windows.Automation.TreeScope]::Descendants, $homeButton)) { return $candidate }
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for Home. Window title: '$($app.MainWindowTitle)'."
}

function Get-Bounds([IntPtr] $handle) {
    $bounds = [WindowPlacementCheck+Rect]::new()
    if (-not [WindowPlacementCheck]::GetWindowRect($handle, [ref]$bounds)) { throw 'Could not read window bounds.' }
    return $bounds
}

function Get-Control($window, $name) {
    $match = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        $control = $window.FindFirst([Windows.Automation.TreeScope]::Descendants, $match)
        if ($control) { return $control }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Missing control: $name"
}

function Choose-Stream($handle, $action) {
    $window = [Windows.Automation.AutomationElement]::FromHandle($handle)
    $button = Get-Control $window 'Open twitch chat'
    $bounds = $button.Current.BoundingRectangle
    if (-not [WindowPlacementCheck]::OpenChannelMenu($handle, [int]($bounds.X + $bounds.Width / 2), [int]($bounds.Y + $bounds.Height / 2))) {
        throw 'Could not open the menu in the test window.'
    }
    $item = Get-Control $window $action
    $item.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

try {
    $null = [IO.Directory]::CreateDirectory($data)
    $fixture = '[{"id":"12826","login":"twitch","displayName":"Twitch","avatarUrl":"","streamLinks":[{"url":"https://example.org/"}]}]'
    [IO.File]::WriteAllText((Join-Path $data 'joined-channels.json'), $fixture)
    foreach ($launch in 1, 2) {
        $handle = [IntPtr]::Zero
        $app = Start-Process -FilePath $exe -ArgumentList "--acceptance-run $run" -WindowStyle Hidden -PassThru
        try {
            $handle = Wait-ForWindow $app
            if ($launch -eq 1) {
                $work = $secondary.WorkingArea
                if (-not [WindowPlacementCheck]::SetWindowPos($handle, [IntPtr]::Zero, ($work.Right - 560), ($work.Top + 48), 520, 650, 0x14)) {
                    throw 'Could not move the test window.'
                }
                Start-Sleep -Milliseconds 400
                $expected = Get-Bounds $handle
                foreach ($action in 'Open live', 'https://example.org/') {
                    Choose-Stream $handle $action
                    $deadline = [DateTime]::UtcNow.AddSeconds(5)
                    do {
                        Start-Sleep -Milliseconds 100
                        $expanded = Get-Bounds $handle
                    } while ($expanded.Left -ge $expected.Left -and [DateTime]::UtcNow -lt $deadline)
                    if ($expanded.Left -ge $expected.Left -or $expanded.Top -ne $expected.Top -or
                        $expanded.Bottom -ne $expected.Bottom -or $expanded.Right -ne $expected.Right) {
                        throw "Opening $action changed the height, right edge, or failed to expand left. Bounds: $($expanded.Left), $($expanded.Top), $($expanded.Right), $($expanded.Bottom)."
                    }
                    Write-Output "$action expanded left by $($expected.Left - $expanded.Left) physical pixels."
                    if ($action -eq 'Open live') {
                        Choose-Stream $handle 'Close stream'
                        $deadline = [DateTime]::UtcNow.AddSeconds(5)
                        do {
                            Start-Sleep -Milliseconds 100
                            $restored = Get-Bounds $handle
                        } while (($restored.Left -ne $expected.Left -or $restored.Right -ne $expected.Right -or
                            $restored.Top -ne $expected.Top -or $restored.Bottom -ne $expected.Bottom) -and [DateTime]::UtcNow -lt $deadline)
                        foreach ($edge in 'Left','Top','Right','Bottom') {
                            if ($restored.$edge -ne $expected.$edge) { throw "Closing the stream changed the standalone $edge from $($expected.$edge) to $($restored.$edge)." }
                        }
                    }
                }
            }
            $screen = [System.Windows.Forms.Screen]::FromHandle($handle)
            if ($screen.DeviceName -ne $secondary.DeviceName) { throw "Launch $launch was on $($screen.DeviceName)." }
            $actual = Get-Bounds $handle
            if ($launch -eq 2) {
                foreach ($edge in 'Left', 'Top', 'Right', 'Bottom') {
                    if ([Math]::Abs($actual.$edge - $expected.$edge) -gt 1) { throw "Restored $edge was $($actual.$edge), expected $($expected.$edge)." }
                }
            }
            Write-Output "Launch $launch on $($screen.DeviceName) at ($($actual.Left), $($actual.Top)) to ($($actual.Right), $($actual.Bottom))."
        } finally {
            if (-not $app.HasExited) {
                if ($handle -eq [IntPtr]::Zero) {
                    $app.Kill()
                    $app.WaitForExit()
                } else {
                    # The process also has a visible Tao helper. Close only the verified app HWND.
                    $null = [WindowPlacementCheck]::PostMessage($handle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                    if (-not $app.WaitForExit(15000)) {
                        $app.Kill()
                        $app.WaitForExit()
                        throw 'The test window did not close normally.'
                    }
                }
            }
            $app.Dispose()
        }
        if ($launch -eq 1) {
            $saved = Get-Content -LiteralPath (Join-Path $data 'window-sizes.json') -Raw | ConvertFrom-Json
            Write-Output "Saved standalone client size $($saved.chat.width) by $($saved.chat.height) on $($saved.placement.monitor)."
        }
    }
} finally {
    $env:WEBVIEW2_USER_DATA_FOLDER = $previousBrowserData
    if (Test-Path -LiteralPath $data) {
        $resolved = (Resolve-Path -LiteralPath $data).ProviderPath
        if ($resolved -ne (Join-Path $dataParent $run)) { throw 'Unexpected acceptance directory.' }
        # WebView2 can briefly hold its test profile after the window process exits.
        for ($attempt = 0; $attempt -lt 20; $attempt++) {
            try { Remove-Item -LiteralPath $resolved -Recurse -Force; break }
            catch { if ($attempt -eq 19) { Write-Warning "Test data still in use at $resolved" } else { Start-Sleep -Milliseconds 250 } }
        }
    }
}
