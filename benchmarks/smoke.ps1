param([switch]$Notifications,[switch]$MotionOnly)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class BarCheck {
 [DllImport("kernel32.dll")] public static extern bool GetSystemPowerStatus([Out] byte[] status);
 [DllImport("user32.dll")] public static extern int GetWindowRgnBox(IntPtr h,out System.Drawing.Rectangle r);
 [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h,int id,out int value,int size);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls,string title);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out System.Drawing.Rectangle r);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,int flags);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,int w,int l);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(int a,int b,out System.Drawing.Rectangle r,int f);
}
'@ -ReferencedAssemblies System.Drawing.Primitives
$ctx=[BarCheck]::SetThreadDpiAwarenessContext(-4)
function Get-WorkRect {
 $rect=[Drawing.Rectangle]::Empty
 [void][BarCheck]::SystemParametersInfoW(48,0,[ref]$rect,0)
 $rect.ToString()
}
function Save-Windbar([IntPtr]$handle,[string]$name) {
 $rect=[Drawing.Rectangle]::Empty
 [void][BarCheck]::GetWindowRect($handle,[ref]$rect)
 $rect.ToString()
 $bitmap=[Drawing.Bitmap]::new(($rect.Width-$rect.X),($rect.Height-$rect.Y))
 $gfx=[Drawing.Graphics]::FromImage($bitmap)
 $dc=$gfx.GetHdc()
 [void][BarCheck]::PrintWindow($handle,$dc,2)
 $gfx.ReleaseHdc($dc)
 if ($name -eq 'picker') {
   # Only inspect the back glyph. Do not write SSIDs or device names to disk.
   $ratio=$bitmap.Width/348
   $lit=0
   for ($i=[int](16*$ratio); $i -lt 38*$ratio; $i++) {
      for ($j=[int](14*$ratio); $j -lt 36*$ratio; $j++) {
         if ($bitmap.GetPixel($i,$j).R -gt 140) {$lit++}
      }
   }
   if ($lit -lt 5){throw 'Missing picker back arrow'}
 } elseif ($name -eq 'inbox') {
   $color=$bitmap.GetPixel([int]($bitmap.Width/2),[int]($bitmap.Width*120/376))
   if ($color.R -ne 31 -or $color.G -ne 34 -or $color.B -ne 38) {throw 'Expected notification card'}
   'Notification card present'
   $scale=$bitmap.Width/376
   $pixels=0
   for ($i=[int](21*$scale); $i -lt 40*$scale; $i++) {
     for ($j=[int](64*$scale); $j -lt 83*$scale; $j++) {
       if ($bitmap.GetPixel($i,$j).ToArgb() -ne $bitmap.GetPixel(2,$j).ToArgb()) {$pixels++}
     }
   }
   if ($pixels -lt 10) {throw 'App icon area is empty'}
   "Header icon present ($pixels pixels)"
 } else {
   $bitmap.Save((Join-Path $PSScriptRoot "../target/$name.png"),[Drawing.Imaging.ImageFormat]::Png)
 }
 $gfx.Dispose()
 $bitmap.Dispose()
}
if (Get-Process windbar -ErrorAction SilentlyContinue) {throw 'Already running'}
$before=Get-WorkRect
"Before $before"
Get-Process explorer | Format-Table Name,Id,WorkingSet64,PrivateMemorySize64
$watch=[Diagnostics.Stopwatch]::StartNew()
$p=Start-Process -FilePath "$PSScriptRoot/../target/release/windbar.exe" -PassThru -WindowStyle Hidden
try {
 do {
 Start-Sleep -Milliseconds 15
 $h=[BarCheck]::FindWindowW('Windbar.Native','Windbar')
 }until ($h -ne [IntPtr]::Zero -or $watch.ElapsedMilliseconds -gt 5000)
 if ($h -eq [IntPtr]::Zero){throw 'Missing AppBar'}
 "Found after $($watch.ElapsedMilliseconds) ms"
 Start-Sleep -Seconds 4
 $h=[BarCheck]::FindWindowW("Windbar.Native","Windbar")
 "During $(Get-WorkRect) DPI $([BarCheck]::GetDpiForWindow($h))"
 Save-Windbar $h 'bar'
 $p.Refresh()
 $cpu=$p.TotalProcessorTime
 $watch.Restart()
 if (!$MotionOnly) {Start-Sleep -Seconds 10}
 $p.Refresh()
 "CPU $($p.TotalProcessorTime-$cpu) in $($watch.Elapsed)"
 Get-Process windbar,explorer | Format-Table Name,Id,WorkingSet64,PrivateMemorySize64,HandleCount
 [void][BarCheck]::PostMessageW($h,0x202,0,([int]([BarCheck]::GetDpiForWindow($h)*0.8)+65536))
 Start-Sleep -Milliseconds 450
 $popup=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
 if ($popup -eq [IntPtr]::Zero){throw 'Missing popup'}
 Save-Windbar $popup 'details'
 [void][BarCheck]::PostMessageW($popup,0x100,27,0)
 Start-Sleep -Milliseconds 200
 if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw 'Escape failed'}
 $barRect=[Drawing.Rectangle]::Empty
 [void][BarCheck]::GetWindowRect($h,[ref]$barRect)
 $scale=[BarCheck]::GetDpiForWindow($h)/96
 $power=[byte[]]::new(12)
 $batteryWidth=0
 if ([BarCheck]::GetSystemPowerStatus($power) -and ($power[1] -band 128) -eq 0) {$batteryWidth=75}
 $width=$barRect.Width-$barRect.X
 $clockX=$width-[int]((175+$batteryWidth)*$scale)
 function Test-WindbarPanel([string]$name,[int]$x,[int[]]$height) {
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 420
   $panel=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
   $bounds=[Drawing.Rectangle]::Empty
   if (![BarCheck]::GetWindowRect($panel,[ref]$bounds) -or !(@($height) | Where-Object {[Math]::Abs($bounds.Height-$bounds.Y-$_*$scale) -le 2})){throw "Unexpected panel for $name"}
   if ($name -eq 'menu' -or $name -eq 'battery') {Save-Windbar $panel $name}
   if ($name -eq 'network') {
      foreach ($arrow in 146,310) {
         [void][BarCheck]::PostMessageW($panel,0x202,0,([int]($arrow*$scale)+65536*[int](79*$scale)))
         Start-Sleep -Milliseconds 650
         Save-Windbar $panel 'picker'
         [void][BarCheck]::PostMessageW($panel,0x20a,-7864320,0)
         Start-Sleep -Milliseconds 100
         if ($arrow -eq 146) {
            [void][BarCheck]::PostMessageW($panel,0x202,0,([int](27*$scale)+65536*[int](26*$scale)))
         } else {
            [void][BarCheck]::PostMessageW($panel,0x100,27,0)
         }
         Start-Sleep -Milliseconds 200
         if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne $panel) {throw 'Network panel closed on back'}
      }
      'Both wireless pickers opened and returned'
   }
   if ($name -eq 'sound') {
      [void][BarCheck]::PostMessageW($panel,0x202,0,([int](250*$scale)+65536*[int](70*$scale)))
      Start-Sleep -Milliseconds 80
      [void][BarCheck]::PostMessageW($panel,0x20a,-7864320,0)
      Start-Sleep -Milliseconds 80
   }
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 330
   if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw "$name did not close"}
   "$name toggle passed"
 }
 Test-WindbarPanel 'menu' ([int](20*$scale)) 254
 Test-WindbarPanel 'network' ($width-[int]((105+$batteryWidth)*$scale)) 394
 Test-WindbarPanel 'sound' ($width-[int]((73+$batteryWidth)*$scale)) 466
 if ($batteryWidth) {Test-WindbarPanel 'battery' ($width-[int](92*$scale)) @(276,320,406,450)}
 [void][BarCheck]::PostMessageW($h,0x202,0,($clockX+65536))
 Start-Sleep -Milliseconds 90
 $calendar=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
 $clip=[Drawing.Rectangle]::Empty
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -ge 458*$scale) {throw 'Expected calendar opening'}
 Start-Sleep -Milliseconds 260
 Save-Windbar $calendar 'calendar'
 function Send-CalendarClick([int]$cx,[int]$cy) {
   $point=[int]($cx*$scale)+65536*[int]($cy*$scale)
   [void][BarCheck]::PostMessageW($calendar,0x202,0,$point)
   Start-Sleep -Milliseconds 100
 }
 Send-CalendarClick 306 81
 Send-CalendarClick 135 433
 Save-Windbar $calendar 'calendar-next'
 Send-CalendarClick 307 26
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -le 54*$scale -or $clip.Height -ge 458*$scale) {throw 'Expected gradual fold'}
 "Folding midpoint $($clip.Height)"
 Start-Sleep -Milliseconds 210
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -gt 54*$scale) {throw 'Calendar did not fold'}
 "Folded height $($clip.Height)"
 Send-CalendarClick 307 26
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -le 54*$scale -or $clip.Height -ge 458*$scale) {throw 'Expected gradual expansion'}
 "Expansion midpoint $($clip.Height)"
 Start-Sleep -Milliseconds 210
 Send-CalendarClick 307 26
 Send-CalendarClick 307 26
 Start-Sleep -Milliseconds 200
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -lt 300*$scale) {throw 'Calendar did not expand'}
 "After reversal $($clip.Height)"
 [void][BarCheck]::PostMessageW($h,0x202,0,($clockX+65536))
 Start-Sleep -Milliseconds 100
 if ([BarCheck]::GetWindowRgnBox($calendar,[ref]$clip) -le 1 -or $clip.Height -ge 458*$scale) {throw 'Expected calendar closing'}
 Start-Sleep -Milliseconds 260
 if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw 'Calendar toggle failed'}
 'Calendar slide and fold passed'
 if ($Notifications) {
   $rect=[Drawing.Rectangle]::Empty
   [void][BarCheck]::GetWindowRect($h,[ref]$rect)
   $x=$rect.Width-$rect.X-[int]([BarCheck]::GetDpiForWindow($h)*0.20)
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   $frames=@()
   $clock=[Diagnostics.Stopwatch]::StartNew()
   while ($clock.ElapsedMilliseconds -lt 600) {
     $inbox=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
     $clip=[Drawing.Rectangle]::Empty
     if ($inbox -ne [IntPtr]::Zero -and [BarCheck]::GetWindowRgnBox($inbox,[ref]$clip) -gt 1) {
       if (!$frames.Count -or $frames[-1] -ne $clip.Height){$frames+=$clip.Height}
     }
     Start-Sleep -Milliseconds 8
   }
   "Visible heights: $frames"
   if ($frames.Count -lt 3 -or $frames[0] -ge $frames[-1]) {throw 'Expected slide animation'}
   $popup=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
   if ($popup -eq [IntPtr]::Zero){throw 'Missing inbox'}
   $frame=1
   if ([BarCheck]::DwmGetWindowAttribute($popup,1,[ref]$frame,4) -ne 0 -or $frame -ne 0) {throw 'DWM frame still enabled'}
   if (!$MotionOnly) {Save-Windbar $popup 'inbox'}
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   $back=@()
   $clock.Restart()
   while ($clock.ElapsedMilliseconds -lt 600) {
     $clip=[Drawing.Rectangle]::Empty
     if ([BarCheck]::GetWindowRgnBox($popup,[ref]$clip) -le 1) {break}
     if (!$back.Count -or $back[-1] -ne $clip.Height){$back+=$clip.Height}
     Start-Sleep -Milliseconds 8
   }
   "Closing heights: $back"
   if ($back.Count -lt 3 -or $back[-1] -ge $back[0]) {throw 'Expected upward slide'}
   if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw 'Second bell click did not close inbox'}
   $bellX=$rect.Width-$rect.X-[int]([BarCheck]::GetDpiForWindow($h)*0.43)
   [void][BarCheck]::PostMessageW($h,0x200,0,($bellX+65536))
   Start-Sleep -Milliseconds 80
   Save-Windbar $h 'bell-hover'
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 250
   $popup=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
   if ($popup -eq [IntPtr]::Zero){throw 'Third bell click did not reopen inbox'}
   'Bell toggle passed'
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 90
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 300
   if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne $popup) {throw 'Reversal replaced popup'}
   if ([BarCheck]::GetWindowRgnBox($popup,[ref]$clip) -le 1 -or $clip.Height -ne $frames[-1]) {throw 'Incomplete reversal'}
   'Reversal passed'
   [void][BarCheck]::PostMessageW($popup,0x100,40,0)
   Start-Sleep -Milliseconds 150
   [void][BarCheck]::PostMessageW($popup,0x100,27,0)
   Start-Sleep -Milliseconds 350
   if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw 'Inbox Escape failed'}
   [void][BarCheck]::PostMessageW($h,0x202,0,($x+65536))
   Start-Sleep -Milliseconds 320
   $popup=[BarCheck]::FindWindowW('Windbar.Native','Windbar Details')
   [void][BarCheck]::PostMessageW($popup,6,0,0)
   Start-Sleep -Milliseconds 90
   if ([BarCheck]::GetWindowRgnBox($popup,[ref]$clip) -le 1 -or $clip.Height -ge $frames[-1]) {throw 'Deactivation did not slide up'}
   Start-Sleep -Milliseconds 260
   if ([BarCheck]::FindWindowW('Windbar.Native','Windbar Details') -ne [IntPtr]::Zero) {throw 'Inbox deactivation failed'}
   'Escape and deactivation passed'
 }
}finally{
 $root=[BarCheck]::FindWindowW('Windbar.Native','Windbar Controller')
 if ($root -ne [IntPtr]::Zero){[void][BarCheck]::PostMessageW($root,16,0,0)}
 if (!$p.WaitForExit(5000)){throw 'Exit timeout'}
 Start-Sleep -Milliseconds 300
 "After $(Get-WorkRect) Exit $($p.ExitCode)"
 [void][BarCheck]::SetThreadDpiAwarenessContext($ctx)
}
