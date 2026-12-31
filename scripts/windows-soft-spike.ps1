# Trial of silent installing and removing (Stage 9.2 of docs/PLAN-NEXT.md). Run by a person, as
# administrator, on a separate test computer. Never on a computer that somebody works on.
#   powershell -ExecutionPolicy Bypass -File windows-soft-spike.ps1 -Name msi-7zip -File C:\x\7z.msi
#   powershell -ExecutionPolicy Bypass -File windows-soft-spike.ps1 -Name nsis -File C:\x\npp.exe -Arguments '/S'
#   ... -Name nsis-remove -File 'C:\Program Files\Notepad++\uninstall.exe' -Arguments '/S'
#   ... -Name hang -File C:\Windows\System32\cmd.exe -Arguments '/c start /b notepad.exe' -Seconds 20
#
# What it changes: it copies the file to ProgramData\LinorSpike\soft, where only SYSTEM and the
# administrators can write, starts it once as SYSTEM with a scheduled task, and deletes the task
# and the copy. The installed program stays: remove it with a second run.
# Nothing is copied when the file is already below Program Files or Windows (an uninstaller).
#
# The program runs inside a job object, like Linor will do it: the script waits for the whole
# tree, and ends the whole tree when the time is over. Every run adds one line to soft.jsonl:
# exit code, time, whether the first process ended before the others (`tree_later`), what was
# left, and which rows came to or went from the list of installed programs. Send that file back.
param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$File,
    [string]$Arguments = '',
    [int]$Seconds = 1800,
    # The part that runs as SYSTEM.
    [switch]$Inner
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:ProgramData 'LinorSpike\soft'
$log = Join-Path $dir 'soft.jsonl'
$task = 'LinorSoftSpike'

function Get-Installed {
    foreach ($root in 'HKLM:\SOFTWARE', 'HKLM:\SOFTWARE\WOW6432Node') {
        foreach ($key in Get-ChildItem "$root\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction SilentlyContinue) {
            $shown = $key.GetValue('DisplayName')
            if ($shown) { "$($key.PSChildName) | $shown | $($key.GetValue('DisplayVersion')) | $($key.GetValue('QuietUninstallString')) | $($key.GetValue('UninstallString'))" }
        }
    }
}

if (-not $Inner) {
    $me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run it as administrator.' }
    New-Item -ItemType Directory -Force $dir | Out-Null
    & icacls.exe $dir /inheritance:r /grant '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'icacls' }
    $source = (Resolve-Path -LiteralPath $File).Path
    $copied = $source -notlike "$env:ProgramFiles\*" -and $source -notlike "${env:ProgramFiles(x86)}\*" -and $source -notlike "$env:windir\*"
    $run = $source
    if ($copied) {
        $run = Join-Path $dir ([IO.Path]::GetFileName($source))
        Copy-Item -LiteralPath $source $run -Force
    }
    $script = Join-Path $dir 'inner.ps1'
    Copy-Item -LiteralPath $PSCommandPath $script -Force
    $quote = { param($Text) "'" + $Text.Replace("'", "''") + "'" }
    $code = "& $(& $quote $script) -Inner -Name $(& $quote $Name) -File $(& $quote $run) -Arguments $(& $quote $Arguments) -Seconds $Seconds"
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
    $action = New-ScheduledTaskAction -Execute "$env:windir\System32\WindowsPowerShell\v1.0\powershell.exe" `
        -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $encoded"
    $lines = if (Test-Path $log) { @(Get-Content $log).Count } else { 0 }
    Register-ScheduledTask -TaskName $task -Action $action -User 'S-1-5-18' -RunLevel Highest -Force | Out-Null
    try {
        Start-ScheduledTask -TaskName $task
        $until = (Get-Date).AddSeconds($Seconds + 60)
        do { Start-Sleep -Seconds 1 } while ((Get-ScheduledTask -TaskName $task).State -eq 'Running' -and (Get-Date) -lt $until)
    } finally {
        Unregister-ScheduledTask -TaskName $task -Confirm:$false
        Remove-Item -LiteralPath $script -Force
        if ($copied) { Remove-Item -LiteralPath $run -Force }
    }
    $now = if (Test-Path $log) { @(Get-Content $log) } else { @() }
    if ($now.Count -le $lines) { throw 'The task has written no result.' }
    Write-Host $now[-1]
    exit 0
}

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
public static class SpikeJob {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Startup {
        public int cb; public string a, desktop, title; public int x, y, w, h, cx, cy, fill, flags;
        public short show, res; public IntPtr res2, i, o, e;
    }
    [StructLayout(LayoutKind.Sequential)] struct Info { public IntPtr process, thread; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)]
    struct Counts { public long a, b, c, d; public int faults, total, active, ended; }
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcessW(string app, StringBuilder line, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string dir, ref Startup s, out Info i);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr sa, string name);
    [DllImport("kernel32", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32", SetLastError = true)] static extern bool TerminateJobObject(IntPtr job, uint code);
    [DllImport("kernel32", SetLastError = true)] static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32", SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr job, int what, out Counts c, int size, IntPtr got);
    [DllImport("kernel32", SetLastError = true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32", SetLastError = true)] static extern bool GetExitCodeProcess(IntPtr process, out uint code);
    [DllImport("kernel32", SetLastError = true)] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    static IntPtr job, process;
    static void Need(bool ok) { if (!ok) throw new Win32Exception(); }
    public static void Start(string line, string dir) {
        job = CreateJobObjectW(IntPtr.Zero, null);
        Need(job != IntPtr.Zero);
        Startup s = new Startup(); s.cb = Marshal.SizeOf(typeof(Startup));
        Info i;
        // CREATE_SUSPENDED: no child can be started outside of the job.
        Need(CreateProcessW(null, new StringBuilder(line), IntPtr.Zero, IntPtr.Zero, false, 0x08000004, IntPtr.Zero, dir, ref s, out i));
        process = i.process;
        if (!AssignProcessToJobObject(job, process)) { Win32Exception e = new Win32Exception(); TerminateProcess(process, 1); throw e; }
        ResumeThread(i.thread);
    }
    public static int Active() {
        Counts c;
        Need(QueryInformationJobObject(job, 1, out c, Marshal.SizeOf(typeof(Counts)), IntPtr.Zero));
        return c.active;
    }
    public static bool FirstEnded() { return WaitForSingleObject(process, 0) == 0; }
    public static int ExitCode() { uint code; Need(GetExitCodeProcess(process, out code)); return unchecked((int)code); }
    public static void End() { Need(TerminateJobObject(job, 1)); }
}
'@

$before = @(Get-Installed)
$result = [ordered]@{ name = $Name; file = [IO.Path]::GetFileName($File); arguments = $Arguments; user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value }
try {
    $line = if ($File -like '*.msi') {
        "`"$env:windir\System32\msiexec.exe`" /i `"$File`" /quiet /norestart $Arguments"
    } else { "`"$File`" $Arguments" }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    [SpikeJob]::Start($line.Trim(), $dir)
    $first = $null
    while ([SpikeJob]::Active() -gt 0 -and $watch.Elapsed.TotalSeconds -lt $Seconds) {
        if ($null -eq $first -and [SpikeJob]::FirstEnded()) { $first = $watch.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 100
    }
    $result.seconds = [Math]::Round($watch.Elapsed.TotalSeconds, 1)
    $result.timed_out = [SpikeJob]::Active() -gt 0
    $result.tree_later = $null -ne $first -and $watch.Elapsed.TotalSeconds - $first -gt 0.5
    if ($result.timed_out) { [SpikeJob]::End(); Start-Sleep -Seconds 2 }
    $result.left = [SpikeJob]::Active()
    $result.exit = [SpikeJob]::ExitCode()
} catch { $result.error = $_.Exception.Message }
# An uninstaller may have left the job, for example through the service of Windows Installer.
Start-Sleep -Seconds 5
$after = @(Get-Installed)
$result.came = @($after | Where-Object { $before -notcontains $_ })
$result.went = @($before | Where-Object { $after -notcontains $_ })
Add-Content -LiteralPath $log -Value (ConvertTo-Json -InputObject $result -Compress -Depth 3) -Encoding UTF8
