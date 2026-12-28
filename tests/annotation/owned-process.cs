// Acceptance-only Windows execution: suspended child -> private unnamed job -> resume.
// No PID/name discovery or global lifecycle management. Compatible with Framework C#.
using System;
using System.Collections;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public sealed class AnnotationOwnedResult {
    public int? Pid, ExitCode;
    public long? BirthFileTime;
    public string Reason = "start_failure", Error, CleanupError;
    public int? NativeErrorCode;
    public string ErrorOperation, ExceptionType;
    public bool Assigned, Resumed, CleanupComplete, LogsClosed, LogsPartial;
    public uint? ActiveAfterCleanup;
}
public static class AnnotationOwnedProcess {
    [StructLayout(LayoutKind.Sequential)] struct SA { public int size; public IntPtr descriptor; [MarshalAs(UnmanagedType.Bool)] public bool inherit; }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI {
        public int cb; public string reserved, desktop, title;
        public int x,y,w,h,cx,cy,fill,flags; public short show, reserved2;
        public IntPtr bytes, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)] struct SIX { public SI si; public IntPtr attributes; }
    [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)] struct BasicLimit {
        public long perProcessTime, perJobTime; public uint flags;
        public UIntPtr minWS, maxWS; public uint activeLimit; public UIntPtr affinity; public uint priority, scheduling;
    }
    [StructLayout(LayoutKind.Sequential)] struct IO { public ulong rOps,wOps,oOps,rBytes,wBytes,oBytes; }
    [StructLayout(LayoutKind.Sequential)] struct Limits { public BasicLimit basic; public IO io; public UIntPtr processMem,jobMem,peakProcessMem,peakJobMem; }
    [StructLayout(LayoutKind.Sequential)] struct Accounting { public long a,b,c,d; public uint faults,total,active,terminated; }
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr CreateJobObjectW(IntPtr sa,string name);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool SetInformationJobObject(IntPtr job,int kind,ref Limits value,int size);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool QueryInformationJobObject(IntPtr job,int kind,out Accounting value,int size,IntPtr returned);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool AssignProcessToJobObject(IntPtr job,IntPtr process);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool TerminateJobObject(IntPtr job,uint code);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool TerminateProcess(IntPtr process,uint code);
    [DllImport("kernel32.dll",SetLastError=true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll",SetLastError=true)] static extern uint WaitForSingleObject(IntPtr handle,uint ms);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr process,out uint code);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool GetProcessTimes(IntPtr process,out long creation,out long exit,out long kernel,out long user);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr CreateFileW(string file,uint access,uint share,ref SA sa,uint creation,uint flags,IntPtr template);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool InitializeProcThreadAttributeList(IntPtr list,int count,int flags,ref IntPtr size);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool UpdateProcThreadAttribute(IntPtr list,uint flags,IntPtr attribute,IntPtr value,IntPtr size,IntPtr previous,IntPtr returned);
    [DllImport("kernel32.dll")] static extern void DeleteProcThreadAttributeList(IntPtr list);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool CreateProcessW(string app,StringBuilder command,IntPtr pa,IntPtr ta,bool inherit,uint flags,IntPtr env,string cwd,ref SIX si,out PI pi);
    static void Require(bool ok,string operation) { if(!ok) throw new Win32Exception(Marshal.GetLastWin32Error(),operation); }
    static uint Active(IntPtr job) {
        Accounting a; Require(QueryInformationJobObject(job,1,out a,Marshal.SizeOf(typeof(Accounting)),IntPtr.Zero),"QueryInformationJobObject"); return a.active;
    }
    static bool EmptyBy(IntPtr job,Stopwatch clock,long deadline) {
        while(true) { if(Active(job)==0) return true; if(clock.ElapsedMilliseconds>=deadline) return false; Thread.Sleep(20); }
    }
    static IntPtr File(string path,uint access,uint creation,ref SA sa) {
        IntPtr h=CreateFileW(path,access,3,ref sa,creation,0x80,IntPtr.Zero);
        Require(h!=new IntPtr(-1),"CreateFileW"); return h;
    }
    public static AnnotationOwnedResult Run(string exe,string arguments,string cwd,IDictionary environment,string stdout,string stderr,int timeout,int drain,int cleanup,Action<int,long> created) {
        var r=new AnnotationOwnedResult(); var clock=Stopwatch.StartNew();
        IntPtr job=IntPtr.Zero,output=IntPtr.Zero,error=IntPtr.Zero,input=IntPtr.Zero,env=IntPtr.Zero,list=IntPtr.Zero,handles=IntPtr.Zero;
        PI pi=new PI(); bool listInitialized=false, processCreated=false;
        try {
            if(timeout<1 || drain<1 || cleanup<1) throw new ArgumentOutOfRangeException("deadlines");
            job=CreateJobObjectW(IntPtr.Zero,null); Require(job!=IntPtr.Zero,"CreateJobObject");
            var limits=new Limits(); limits.basic.flags=0x2000; // KILL_ON_JOB_CLOSE, NO breakaway flags.
            Require(SetInformationJobObject(job,9,ref limits,Marshal.SizeOf(typeof(Limits))),"SetInformationJobObject");
            var sa=new SA {size=Marshal.SizeOf(typeof(SA)),inherit=true};
            output=File(stdout,0x40000000,1,ref sa); error=File(stderr,0x40000000,1,ref sa); input=File("NUL",0x80000000,3,ref sa);
            IntPtr bytes=IntPtr.Zero; InitializeProcThreadAttributeList(IntPtr.Zero,1,0,ref bytes);
            list=Marshal.AllocHGlobal(bytes); Require(InitializeProcThreadAttributeList(list,1,0,ref bytes),"InitializeProcThreadAttributeList"); listInitialized=true;
            handles=Marshal.AllocHGlobal(IntPtr.Size*3); Marshal.WriteIntPtr(handles,0,input); Marshal.WriteIntPtr(handles,IntPtr.Size,output); Marshal.WriteIntPtr(handles,IntPtr.Size*2,error);
            Require(UpdateProcThreadAttribute(list,0,new IntPtr(0x20002),handles,new IntPtr(IntPtr.Size*3),IntPtr.Zero,IntPtr.Zero),"handle inheritance allowlist");
            var keys=new System.Collections.Generic.List<string>(); foreach(string key in environment.Keys) keys.Add(key); keys.Sort(StringComparer.OrdinalIgnoreCase);
            var block=new StringBuilder(); foreach(string key in keys) block.Append(key).Append('=').Append(environment[key]).Append('\0'); block.Append('\0');
            env=Marshal.StringToHGlobalUni(block.ToString());
            var si=new SIX(); si.si.cb=Marshal.SizeOf(typeof(SIX)); si.si.flags=0x100; si.si.input=input; si.si.output=output; si.si.error=error; si.attributes=list;
            // Executable is supplied separately: no PATH search or ambiguous argv[0].
            Require(CreateProcessW(exe,new StringBuilder("\""+exe+"\" "+arguments),IntPtr.Zero,IntPtr.Zero,true,0x4|0x400|0x80000|0x08000000,env,cwd,ref si,out pi),"CreateProcessW");
            processCreated=true; r.Pid=pi.pid;
            long birth,exit,kernel,user; Require(GetProcessTimes(pi.process,out birth,out exit,out kernel,out user),"GetProcessTimes"); r.BirthFileTime=birth;
            // Persist identity while suspended, BEFORE any child instruction can run.
            created(pi.pid,birth);
            r.Reason="containment_failure";
            Require(AssignProcessToJobObject(job,pi.process),"AssignProcessToJobObject (refusing uncontained execution)"); r.Assigned=true;
            Require(ResumeThread(pi.thread)!=0xffffffff,"ResumeThread"); r.Resumed=true;
            r.Reason="execution_error";
            long remaining=Math.Max(0,timeout-clock.ElapsedMilliseconds);
            uint wait=WaitForSingleObject(pi.process,(uint)remaining);
            if(wait==0x102) r.Reason="run_timeout";
            else {
                Require(wait==0,"WaitForSingleObject"); uint code; Require(GetExitCodeProcess(pi.process,out code),"GetExitCodeProcess"); r.ExitCode=unchecked((int)code);
                // Files avoid pipe EOF waits. Descendant lifetime is still bounded explicitly.
                if(!EmptyBy(job,clock,clock.ElapsedMilliseconds+drain)) r.Reason="descendant_drain_timeout";
                else r.Reason=code==0?"completed":"nonzero_exit";
            }
        } catch(Exception e) {
            r.ExceptionType=e.GetType().FullName;
            var native=e as Win32Exception;
            if(native!=null) { r.NativeErrorCode=native.NativeErrorCode; r.ErrorOperation=native.Message; }
            else r.ErrorOperation=processCreated && !r.Resumed?"created_callback":"managed_execution";
            r.Error=r.ErrorOperation+" failed ("+r.ExceptionType+")";
        }
        finally {
            long cleanupDeadline=clock.ElapsedMilliseconds+cleanup;
            try {
                if(processCreated) {
                    if(r.Assigned) {
                        if(Active(job)>0) Require(TerminateJobObject(job,0xdead),"TerminateJobObject owned job");
                        r.CleanupComplete=EmptyBy(job,clock,cleanupDeadline);
                        r.ActiveAfterCleanup=Active(job);
                    } else {
                        // The retained process handle is still suspended and has no descendants.
                        Require(TerminateProcess(pi.process,0xdead),"TerminateProcess suspended child");
                        r.CleanupComplete=true; r.ActiveAfterCleanup=0;
                    }
                    uint reaped=WaitForSingleObject(pi.process,(uint)Math.Max(0,cleanupDeadline-clock.ElapsedMilliseconds));
                    r.CleanupComplete=r.CleanupComplete && reaped==0;
                    if(!r.CleanupComplete) r.CleanupError="Owned job/process cleanup deadline exceeded; final job-handle close requests termination, but reaping is NOT verified.";
                } else { r.CleanupComplete=true; r.ActiveAfterCleanup=0; }
            } catch(Exception e) { r.CleanupComplete=false; r.CleanupError=e.Message; }
            // Close only handles created here; the job is non-inheritable and unnamed.
            // Last-handle close is a fail-safe even if normal termination/query failed.
            if(pi.thread!=IntPtr.Zero) CloseHandle(pi.thread);
            if(pi.process!=IntPtr.Zero) CloseHandle(pi.process);
            if(job!=IntPtr.Zero) CloseHandle(job);
            if(input!=IntPtr.Zero && input!=new IntPtr(-1)) CloseHandle(input);
            if(output!=IntPtr.Zero && output!=new IntPtr(-1)) CloseHandle(output);
            if(error!=IntPtr.Zero && error!=new IntPtr(-1)) CloseHandle(error);
            if(listInitialized) DeleteProcThreadAttributeList(list);
            if(list!=IntPtr.Zero) Marshal.FreeHGlobal(list);
            if(handles!=IntPtr.Zero) Marshal.FreeHGlobal(handles);
            if(env!=IntPtr.Zero) Marshal.FreeHGlobal(env);
            r.LogsClosed=r.CleanupComplete;
            r.LogsPartial=r.Reason!="completed" && r.Reason!="nonzero_exit";
        }
        return r;
    }
}
