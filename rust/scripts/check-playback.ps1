# Pustí v Lumenu červené video a z obrazovky přečte, jestli je opravdu vidět:
# v okně, na celé obrazovce i po návratu.
param([string]$Exe)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public struct Box { public int L, T, R, B; }
public static class Win {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Box b);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int width, int height, bool paint);
}
"@
[Win]::SetProcessDPIAware() | Out-Null
$env:LUMEN_DATA = Join-Path ([IO.Path]::GetTempPath()) "lumen-check"

function Get-Pixels($window) {
  $box = New-Object Box
  [Win]::GetWindowRect($window, [ref]$box) | Out-Null
  $shot = New-Object Drawing.Bitmap ($box.R - $box.L), ($box.B - $box.T)
  [Drawing.Graphics]::FromImage($shot).CopyFromScreen($box.L, $box.T, 0, 0, $shot.Size)
  $middle = $shot.GetPixel($shot.Width / 2, $shot.Height / 2)
  # Panel ovládání dole je průsvitný: červené video pod ním ztmavne.
  $panel = $shot.GetPixel($shot.Width / 2, $shot.Height - 60)
  # Roh okna je vykrojený, vidět je bílá plocha za ním.
  $corner = $shot.GetPixel(2, 2)
  [pscustomobject]@{ Corner = $corner; Size = $shot.Size; Middle = $middle; Panel = $panel }
}

$behind = New-Object Windows.Forms.Form -Property @{ BackColor = "White"; FormBorderStyle = "None"; WindowState = "Maximized"; ShowInTaskbar = $false }
$behind.Show()
[Windows.Forms.Application]::DoEvents()
# Čtvercové video má černé pruhy jen po stranách, pod lištou je vždy obraz.
$app = Start-Process $Exe "av://lavfi:color=c=red:s=720x720" -PassThru
try {
  Start-Sleep 10
  # Celé okno musí být na obrazovce, jinak není co číst.
  $app.Refresh()
  [Win]::MoveWindow($app.MainWindowHandle, 0, 0, 1000, 700, $true) | Out-Null
  Start-Sleep 3
  foreach ($step in "okno", "celá obrazovka", "zpět v okně") {
    [Windows.Forms.Application]::DoEvents()
    $app.Refresh()
    if ($app.HasExited) { throw "Lumen skončil s kódem $($app.ExitCode)" }
    [Win]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
    if ($step -ne "okno") { [Windows.Forms.SendKeys]::SendWait("f"); Start-Sleep 5 }
    $hidden = Get-Pixels $app.MainWindowHandle
    [Windows.Forms.SendKeys]::SendWait("m"); Start-Sleep -Milliseconds 500
    $shown = Get-Pixels $app.MainWindowHandle
    Start-Sleep -Milliseconds 1500
    $gone = Get-Pixels $app.MainWindowHandle
    echo "::notice::${step} $($shown.Size): video $($hidden.Middle.R), lišta $($shown.Panel.R), po schování $($gone.Panel.R), roh $($hidden.Corner.R)"
    if ($hidden.Middle.R -lt 200 -or $hidden.Middle.G -gt 60) { throw "${step}: video není vidět" }
    if (($hidden.Corner.R -gt 200) -ne ($step -ne "celá obrazovka")) { throw "${step}: rohy okna nesedí" }
    if ($shown.Panel.R -gt 190 -or $shown.Panel.R -lt 30) { throw "${step}: lišta není průsvitná" }
    if ($gone.Panel.R -lt 240) { throw "${step}: lišta se neschovala" }
  }
  if (-not (Test-Path $env:LUMEN_DATA/lumen.db)) { throw "data se neuložila" }
  $app.CloseMainWindow() | Out-Null
  if (-not $app.WaitForExit(10000)) { throw "Lumen se nezavřel" }
} finally {
  $behind.Close()
  if (-not $app.HasExited) { $app.Kill() }
}
