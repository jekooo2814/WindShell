# Run against a running Windbar with the standard right-hand bell and closed popups.
$ErrorActionPreference='Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.Collections.Generic;
public static class SlideProbe {
 [StructLayout(LayoutKind.Sequential)] public struct Box { public int left,top,right,bottom; }
 [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string cls,string title);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Box r);
 [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr h,out Box r);
 [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h,uint m,int w,int l);
 [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
 public static void Run(){
 var old=SetThreadDpiAwarenessContext((IntPtr)(-4));
 try{
 var h=FindWindowW("Windbar.Native","Windbar");
 if(h==IntPtr.Zero || FindWindowW("Windbar.Native","Windbar Details")!=IntPtr.Zero) throw new Exception("Expected Windbar with no popup");
 Box bar;
 GetWindowRect(h,out bar);
 int x=bar.right-bar.left-(int)(GetDpiForWindow(h)*0.43);
 var frames=new List<double>();
 var watch=Stopwatch.StartNew();
 PostMessageW(h,0x202,0,x+65536);
 IntPtr p=IntPtr.Zero;
 int last=0;
 while(watch.ElapsedMilliseconds<550){
 if(p==IntPtr.Zero)p=FindWindowW("Windbar.Native","Windbar Details");
 Box r;
 if(p!=IntPtr.Zero && GetWindowRgnBox(p,out r)>1 && last!=r.bottom){
 last=r.bottom;
 frames.Add(watch.Elapsed.TotalMilliseconds);
 }
 var next=watch.ElapsedTicks+Stopwatch.Frequency/2000; while(watch.ElapsedTicks<next) System.Threading.Thread.SpinWait(32);
 }
 if(p!=IntPtr.Zero)PostMessageW(p,0x100,27,0);
 if(frames.Count<2)throw new Exception("No slide");
 var times=new List<string>();
 for(int i=1;i<frames.Count;i++)times.Add((frames[i]-frames[i-1]).ToString("F1"));
 Console.WriteLine("Changes {0}, first {1:F1} ms, end {2:F1} ms, intervals {3}",frames.Count,frames[0],frames[frames.Count-1],String.Join(" ",times));
 }finally{SetThreadDpiAwarenessContext(old);}
 }
}
'@
1..3 | ForEach-Object { [SlideProbe]::Run(); Start-Sleep -Milliseconds 250 }
