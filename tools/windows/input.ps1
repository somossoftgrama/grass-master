# Drives the Grass Master editor window with real mouse input. Actions come from gt\input_actions.txt:
#   drag X Y DY   |   click X Y   |   wheel X Y N   (X,Y are client coordinates of the editor window)
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public class W {
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 public delegate bool EnumProc(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, int d, UIntPtr e);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
 public static IntPtr LP(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
 [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
 [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 public static string Describe(IntPtr h) { var c = new StringBuilder(128); GetClassName(h, c, 128); var t = new StringBuilder(128); GetWindowText(h, t, 128); return "class=" + c + " title=" + t; }
 public struct RECT { public int L, T, R, B; }
 public struct POINT { public int X, Y; }
 public static IntPtr Find(string part) {
   IntPtr found = IntPtr.Zero;
   EnumWindows((h, l) => { if (!IsWindowVisible(h)) return true; var sb = new StringBuilder(256); GetWindowText(h, sb, 256);
     if (sb.ToString().Contains(part)) { found = h; return false; } return true; }, IntPtr.Zero);
   return found;
 }
}
"@
[W]::SetProcessDPIAware() | Out-Null
$gt = "$env:LOCALAPPDATA\Temp\gt"
$log = "$gt\input.log"
"start" | Out-File $log
$h = [W]::Find('Grass Master')
if ($h -eq [IntPtr]::Zero) { "NO WINDOW" | Out-File -Append $log; 'fail' | Out-File "$gt\input.done"; exit 1 }
[W]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 400
$pt = New-Object W+POINT
[W]::ClientToScreen($h, [ref]$pt) | Out-Null
$rc = New-Object W+RECT
[W]::GetClientRect($h, [ref]$rc) | Out-Null
"client origin $($pt.X),$($pt.Y) size $($rc.R)x$($rc.B)" | Out-File -Append $log
function Probe($tag) {
  $cp = New-Object W+POINT; [W]::GetCursorPos([ref]$cp) | Out-Null
  $wh = [W]::WindowFromPoint($cp); $root = [W]::GetAncestor($wh, 2); $fg = [W]::GetForegroundWindow()
  "probe $tag cursor=$($cp.X),$($cp.Y) under=[$([W]::Describe($wh))] root=[$([W]::Describe($root))] foreground=[$([W]::Describe($fg))] target=[$([W]::Describe($h))] rootIsTarget=$($root -eq $h)" | Out-File -Append $log
}
function MoveCursor($x, $y) { [W]::SetCursorPos($pt.X + [int]$x, $pt.Y + [int]$y) | Out-Null; Start-Sleep -Milliseconds 60 }
$cp0 = New-Object W+POINT; $cp0.X = $pt.X + 50; $cp0.Y = $pt.Y + 100
$child = [W]::WindowFromPoint($cp0)
"child window: $([W]::Describe($child))" | Out-File -Append $log
function PMove($x,$y) { [W]::PostMessage($child, 0x0200, [IntPtr]0, [W]::LP([int]$x,[int]$y)) | Out-Null; Start-Sleep -Milliseconds 40 }
foreach ($line in Get-Content "$gt\input_actions.txt") {
  $p = $line.Trim().Split(' ')
  if ($p.Length -lt 3) { continue }
  switch ($p[0]) {
    'pdrag'  { PMove $p[1] $p[2]; Start-Sleep -Milliseconds 80; [W]::PostMessage($child, 0x0201, [IntPtr]1, [W]::LP([int]$p[1],[int]$p[2])) | Out-Null; Start-Sleep -Milliseconds 80
              for ($i = 1; $i -le 12; $i++) { [W]::PostMessage($child, 0x0200, [IntPtr]1, [W]::LP([int]$p[1],[int]([int]$p[2] + [int]$p[3] * $i / 12))) | Out-Null; Start-Sleep -Milliseconds 40 }
              [W]::PostMessage($child, 0x0202, [IntPtr]0, [W]::LP([int]$p[1],[int]([int]$p[2] + [int]$p[3]))) | Out-Null; Start-Sleep -Milliseconds 250 }
    'pclick' { PMove $p[1] $p[2]; Start-Sleep -Milliseconds 80; [W]::PostMessage($child, 0x0201, [IntPtr]1, [W]::LP([int]$p[1],[int]$p[2])) | Out-Null; Start-Sleep -Milliseconds 90
              [W]::PostMessage($child, 0x0202, [IntPtr]0, [W]::LP([int]$p[1],[int]$p[2])) | Out-Null; Start-Sleep -Milliseconds 400 }
    'sdrag'  { MoveCursor $p[1] $p[2]; Start-Sleep -Milliseconds 600; [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 700
              for ($i = 1; $i -le 10; $i++) { MoveCursor $p[1] ([int]$p[2] + [int]$p[3] * $i / 10); Start-Sleep -Milliseconds 300 }
              Start-Sleep -Milliseconds 500; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 800 }
    'sclick' { MoveCursor $p[1] $p[2]; Start-Sleep -Milliseconds 600; [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 500; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 800 }
    'swheel' { MoveCursor $p[1] $p[2]; Start-Sleep -Milliseconds 600; for ($i = 0; $i -lt [int]$p[3]; $i++) { [W]::mouse_event(0x800,0,0,120,[UIntPtr]::Zero); Start-Sleep -Milliseconds 500 }; Start-Sleep -Milliseconds 600 }
    'sdclick' { MoveCursor $p[1] $p[2]; Start-Sleep -Milliseconds 600
              [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90
              [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 1200 }
    'probe' { MoveCursor $p[1] $p[2]; Probe "at $($p[1]),$($p[2])" }
    'drag'  { MoveCursor $p[1] $p[2]; [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80
              for ($i = 1; $i -le 12; $i++) { MoveCursor $p[1] ([int]$p[2] + [int]$p[3] * $i / 12); }
              [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 200 }
    'click' { MoveCursor $p[1] $p[2]; [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 400 }
    'wheel' { MoveCursor $p[1] $p[2]; for ($i = 0; $i -lt [int]$p[3]; $i++) { [W]::mouse_event(0x800,0,0,120,[UIntPtr]::Zero); Start-Sleep -Milliseconds 120 }; Start-Sleep -Milliseconds 300 }
  }
  "did: $line" | Out-File -Append $log
}
'ok' | Out-File "$gt\input.done"
