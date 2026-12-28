// Real child-process fixture. Never imports the acceptance executor.
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public class OwnedProcessFixture {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI {
        public int cb; public string reserved, desktop, title;
        public int x,y,w,h,cx,cy,fill,flags; public short show, reserved2;
        public IntPtr bytes, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public int pid, tid; }
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool CreateProcessW(string app, StringBuilder command, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string cwd, ref SI si, out PI pi);
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    public static int Main(string[] args) {
        Console.WriteLine("fixture-start:"+args[0]); Console.Out.Flush();
        Console.Error.WriteLine("fixture-stderr"); Console.Error.Flush();
        if(args[0]=="success") return 0;
        if(args[0]=="nonzero") return 17;
        if(args[0]=="child") {
            using(var p=Process.GetCurrentProcess()) File.WriteAllText(args[1],p.Id+"|"+p.StartTime.ToUniversalTime().Ticks);
            Console.WriteLine("child-inherited-output"); Console.Out.Flush();
            Thread.Sleep(30000); return 0;
        }
        string exe=Process.GetCurrentProcess().MainModule.FileName;
        var si=new SI {cb=Marshal.SizeOf(typeof(SI)),flags=0x100,input=GetStdHandle(-10),output=GetStdHandle(-11),error=GetStdHandle(-12)};
        PI pi;
        if(!CreateProcessW(exe,new StringBuilder("\""+exe+"\" child \""+args[1]+"\""),IntPtr.Zero,IntPtr.Zero,true,0,IntPtr.Zero,null,ref si,out pi)) throw new System.ComponentModel.Win32Exception();
        CloseHandle(pi.thread); CloseHandle(pi.process);
        var watch=Stopwatch.StartNew();
        while(!File.Exists(args[1]) && watch.ElapsedMilliseconds<5000) Thread.Sleep(10);
        if(!File.Exists(args[1])) return 23;
        Console.WriteLine("parent-child-ready"); Console.Out.Flush();
        if(args[0]=="parent-exit") return 0;
        Thread.Sleep(30000); return 0;
    }
}
