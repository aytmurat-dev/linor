# Runs the installed student programs on a disposable Windows machine of GitHub Actions:
# service, agent, helper, UI, lock, rights of an ordinary user, removal.
# It changes the system, so it refuses to run anywhere else.
# It does not replace the human tests of Stage 1.10.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for a disposable GitHub Actions machine.' }
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$setup = Join-Path $root 'dist\student\linor-student-setup.exe'
$xtask = Join-Path $root 'target\debug\xtask.exe'
$out = Join-Path $root 'dist\smoke'
$work = Join-Path $env:RUNNER_TEMP 'linor-smoke'
$install = 'C:\Program Files\Linor\Student'
$data = 'C:\ProgramData\Linor\Student'
$windowsKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$script:failed = 0
$script:dnsBefore = ''
New-Item -ItemType Directory -Force $out, $work | Out-Null

function Check {
    param([string]$Name, [scriptblock]$Test)
    $detail = ''
    try { $ok = [bool](& $Test) } catch { $ok = $false; $detail = " ($($_.Exception.Message))" }
    if ($ok) { Write-Host "PASS  $Name" } else { $script:failed++; Write-Host "FAIL  $Name$detail" }
}

# Seconds until the condition holds, or $null.
function Wait-For {
    param([scriptblock]$Test, [double]$Seconds)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return [Math]::Round($watch.Elapsed.TotalSeconds, 2) }
        Start-Sleep -Milliseconds 50
    }
    return $null
}

# Native programs write to stderr, which must not stop this script.
function Run {
    param([string]$Exe, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    # `ToString` leaves out the position text that PowerShell adds to stderr lines.
    return (& $Exe @Arguments 2>&1 | ForEach-Object { $_.ToString() }) -join "`n"
}

function Call {
    param([string]$Op, [string]$Json = '{}', [string]$Alpn = 'session', [string]$Org = $script:org)
    $file = Join-Path $work 'args.json'
    [IO.File]::WriteAllText($file, $Json)
    return Run $xtask @('dev', 'call', '--org', $Org, '--addr', '127.0.0.1:47801',
        '--agent', $script:pk, '--alpn', $Alpn, '--op', $Op, '--args', "@$file")
}

# The comma keeps an array of one element an array.
function Get-Program { param([string]$Name) , @(Get-CimInstance Win32_Process -Filter "Name='$Name'") }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Desk {
    [DllImport("user32.dll", SetLastError = true)]
    static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desk);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool GetUserObjectInformationW(IntPtr obj, int index, StringBuilder text, int size, out int need);
    [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();
    public static string Input() {
        IntPtr desk = OpenInputDesktop(0, false, 1);
        if (desk == IntPtr.Zero) return "error " + Marshal.GetLastWin32Error();
        var text = new StringBuilder(128); int need;
        GetUserObjectInformationW(desk, 2, text, 256, out need);
        CloseDesktop(desk);
        return text.ToString();
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr CreateDesktopW(string name, IntPtr a, IntPtr b, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr OpenDesktopW(string name, uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] static extern bool SwitchDesktop(IntPtr desk);
    // A desktop with the old fixed name, as a student could prepare it; stays open.
    public static bool Prepare(string name) {
        return CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero) != IntPtr.Zero;
    }
    // Goes back to the desktop of the user again and again, as a program of a student could.
    // Returns the share of the time with that desktop on the screen, percent.
    public static int Fight(int ms) {
        IntPtr user = OpenDesktopW("Default", 0, false, 0x100);
        int all = 0, open = 0;
        var clock = System.Diagnostics.Stopwatch.StartNew();
        while (clock.ElapsedMilliseconds < ms) {
            if (Input() == "Default") open++;
            all++;
            SwitchDesktop(user);
            System.Threading.Thread.Sleep(5);
        }
        CloseDesktop(user);
        return 100 * open / Math.Max(all, 1);
    }
}
'@

function Save-Screen {
    param([string]$Name)
    try {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $area = [Windows.Forms.SystemInformation]::VirtualScreen
        $image = New-Object Drawing.Bitmap $area.Width, $area.Height
        $graphics = [Drawing.Graphics]::FromImage($image)
        $graphics.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
        $image.Save((Join-Path $out "$Name.png"))
    } catch { Write-Host "no screenshot: $($_.Exception.Message)" }
}

# Runs PowerShell text as an ordinary user and returns what it wrote to the result file.
function As-Student {
    param([string]$Code)
    $id = [Guid]::NewGuid().ToString('N')
    $result = "C:\Users\Public\linor-$id.txt"
    $full = "try { `$r = & { $Code } } catch { `$r = 'ERROR ' + `$_.Exception.Message }; [IO.File]::WriteAllText('$result', [string]`$r)"
    # The command line of a process of another user may have only 1024 characters.
    $file = "C:\Users\Public\linor-$id.ps1"
    [IO.File]::WriteAllText($file, $full)
    $process = Start-Process powershell.exe -Credential $script:student -LoadUserProfile -PassThru `
        -WorkingDirectory 'C:\Users\Public' -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $file
    if (-not $process.WaitForExit(60000)) { throw 'the user process did not end' }
    if (-not (Test-Path $result)) { throw 'the user process left no result' }
    $text = [IO.File]::ReadAllText($result)
    Write-Host "      student: $text"
    return $text
}

$os = Get-ItemProperty $windowsKey
$session = (Get-Process -Id $PID).SessionId
Write-Host "Windows: $($os.ProductName) $($os.EditionID) $($os.CurrentBuildNumber); session $session, console $([Desk]::WTSGetActiveConsoleSessionId()), input desktop $([Desk]::Input())"

$script:org = Join-Path $work 'org'
$foreign = Join-Path $work 'foreign'
Run $xtask @('dev', 'org-new', '--out', $org) | Write-Host
Run $xtask @('dev', 'org-new', '--out', $foreign) | Write-Host
$room = Join-Path $org 'room.lnrroom'

# ---- installer ----
Run $setup @('install', '--room', $room, '--quiet', '--no-reboot') | Write-Host
$code = $LASTEXITCODE
Check "setup refuses Windows Server (exit code $code)" { $code -eq 3 -and -not (Test-Path $data) }

# This server has no Keyboard Filter and no UWF. The installer warns about them and goes on, so
# every other step is followed to its end (H07-01).
function Install-Student {
    param([string[]]$More = @())
    $edition = $os.EditionID
    Set-ItemProperty $windowsKey EditionID 'Enterprise'
    try { Run $setup (@('install', '--quiet', '--no-reboot') + $More) | Write-Host; return $LASTEXITCODE }
    finally { Set-ItemProperty $windowsKey EditionID $edition }
}
$code = Install-Student @('--room', $room)
Check "the installer reports success (exit code $code)" { $code -eq 0 -or $code -eq 3010 }
Check 'the installer itself registered and started the service' { (Get-Service LinorAgent).Status -eq 'Running' }
Check 'setup wrote the programs and the room' {
    (Test-Path "$install\linor-launcher.exe") -and (Test-Path "$data\state\room.json") -and
    (Test-Path "$data\bin\$((Get-Content "$data\current.txt" -Raw).Trim())\linor-agent.exe")
}
if (-not (Get-Service LinorAgent -ErrorAction SilentlyContinue)) {
    Write-Host 'the rest of the installation is done by this script'
    Run "$install\linor-launcher.exe" @('install-service') | Write-Host
    Start-Service LinorAgent
}

$logs = { '' }
try {
# ---- service and its programs ----
$bin = Join-Path $data "bin\$((Get-Content "$data\current.txt" -Raw).Trim())"
Check 'service runs as LocalSystem' {
    $s = Get-CimInstance Win32_Service -Filter "Name='LinorAgent'"
    $s.State -eq 'Running' -and $s.StartName -eq 'LocalSystem'
}
$t = Wait-For { (Get-Program 'linor-agent.exe').Count -eq 1 -and (Test-Path "$data\state\identity.key") } 20
Check "agent started ($t s)" { $null -ne $t }
$t = Wait-For { (Get-Program 'linor-helper.exe').Count -eq 1 -and (Get-Program 'linor-student-ui.exe').Count -eq 1 } 20
Check "helper and UI started in the console session ($t s)" { $null -ne $t }
$logs = { (Get-ChildItem "$data\logs" -File | ForEach-Object { $f = [IO.File]::Open($_.FullName, 'Open', 'Read', 'ReadWrite,Delete'); $r = New-Object IO.StreamReader $f; $r.ReadToEnd(); $r.Dispose() }) -join "`n" }
$t = Wait-For { $l = & $logs; $l -match 'helper is ready' -and $l -match 'student UI is ready' } 30
Check "helper and UI connected to the agent ($t s)" { $null -ne $t }
Check 'helper is SYSTEM, UI is the logged-on user' {
    $h = Invoke-CimMethod -InputObject (Get-Program 'linor-helper.exe')[0] -MethodName GetOwner
    $u = Invoke-CimMethod -InputObject (Get-Program 'linor-student-ui.exe')[0] -MethodName GetOwner
    Write-Host "      helper: $($h.User), UI: $($u.User)"
    $h.User -eq 'SYSTEM' -and $u.User -eq $env:USERNAME
}
$t = Wait-For { @(Get-NetFirewallRule -Name 'Linor LAN', 'Linor Discovery' -ErrorAction SilentlyContinue).Count -eq 2 } 60
Check "firewall rules exist ($t s)" { $null -ne $t }
Get-NetFirewallRule -Name 'Linor*' -ErrorAction SilentlyContinue |
    Format-Table Name, Enabled, Direction, Action, Profile -AutoSize | Out-String | Write-Host
Run 'icacls.exe' @($data) | Write-Host
Check 'data directory belongs to SYSTEM and Administrators only' {
    $rules = (Get-Acl $data).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
    -not @($rules | Where-Object { @('S-1-5-18', 'S-1-5-32-544') -notcontains $_.IdentityReference.Value })
}

# ---- commands of the teacher ----
$script:pk = (Run $xtask @('dev', 'public-key', '--seed-file', "$data\state\identity.key")).Trim()
Write-Host "agent key: $pk"
Check 'agent waits for approval and refuses commands' {
    $r = Call 'lock.set' '{"on":true}'; Write-Host $r; $r -match '"pending"' -and $r -match 'error'
}
$doc = (Run $xtask @('dev', 'membership', '--org', $org, '--agent', $pk, '--name', 'PC-01')).Trim()
Check 'approval' { $r = Call 'membership.put' "{`"doc`":$doc}" 'admin'; Write-Host $r; $r -notmatch 'error' }
Check 'key of another organization is unauthorized' { $r = Call 'status.get' '{}' 'session' $foreign; Write-Host $r; $r -match 'unauthorized' }
$lesson = "{`"lesson_id`":`"$([Guid]::NewGuid())`",`"owner_name`":`"Smoke`"}"
Check 'lesson starts' { $r = Call 'lesson.claim' $lesson; $r -match 'lesson.claim:' -and $r -notmatch 'error' }

Check 'input desktop is Default before the lock' { [Desk]::Input() -eq 'Default' }
Check 'a desktop with the name of the lock is prepared' { [Desk]::Prepare('LinorLock') }
foreach ($round in 1..3) {
    $r = Call 'lock.set' '{"on":true,"text":"Smoke"}'
    $t = Wait-For { [Desk]::Input() -ne 'Default' } 10
    Check "lock $round changes the desktop ($t s after the reply; now $([Desk]::Input()))" { $null -ne $t -and $t -le 1 }
    Check "lock $round does not use the prepared desktop" { [Desk]::Input() -ne 'LinorLock' }
    if ($round -eq 3) {
        Start-Sleep 4
        $r = Call 'status.get' '{}'
        # The word is also in the list of what the computer can do.
        $noLock = '"problems":\s*\[[^\]]*"lock"'
        Check 'the lock screen is reported as shown' { $r -match '"problems"' -and $r -notmatch $noLock }
        $share = [Desk]::Fight(5000)
        Write-Host "      the desktop of the user was open $share % of the time"
        $r = Call 'status.get' '{}'
        Check 'a program that leaves the lock screen is reported' { $r -match $noLock }
    }
    $r = Call 'lock.set' '{"on":false}'
    $t = Wait-For { [Desk]::Input() -eq 'Default' } 10
    Check "unlock $round ($t s after the reply)" { $null -ne $t -and $t -le 1 }
}
$words = ('xabar ' * 83).Trim() + 'OXR'
$message = Call 'msg.show' "{`"text`":`"$words`",`"duration_s`":20}"
Start-Sleep 4
Save-Screen 'message'
Check "message of $($words.Length) characters is accepted" { $message -match 'msg.show:' -and $message -notmatch 'error' }

# ---- pictures of the screen and a demonstration (Phase 4) ----
$screen = Start-Job {
    & $using:xtask dev screen --org $using:org --addr 127.0.0.1:47801 --agent $using:pk --out $using:work --demo-s 12 2>&1 | ForEach-Object { $_.ToString() }
}
Start-Sleep 9
Save-Screen 'demo'
$r = (Wait-Job $screen -Timeout 60 | Receive-Job) -join "`n"
Write-Host $r
Check 'small picture of the screen' { $r -match 'thumb: 3\d\dx\d+ \d{4,} bytes' }
Check 'view of the screen and its refresh' { $r -match 'view: \d+x\d+ \d+ tiles' -and $r -match 'refresh: complete' }
Check 'demonstration' { $r -match 'demo: \d+ frames' }
Check 'the small picture shows the desktop' {
    Copy-Item "$work\thumb.jpg" $out
    Add-Type -AssemblyName System.Drawing
    $picture = [Drawing.Bitmap]::FromFile("$work\thumb.jpg")
    $colors = @{}
    for ($x = 0; $x -lt $picture.Width; $x += 8) { for ($y = 0; $y -lt $picture.Height; $y += 8) { $colors[$picture.GetPixel($x, $y).ToArgb()] = 1 } }
    $picture.Dispose()
    Write-Host "$($colors.Count) colors"
    $colors.Count -gt 3
}
$r = Call 'lesson.claim' $lesson

# ---- native messaging host of the browser extension (Phase 5) ----
$bin = Split-Path (Get-Program 'linor-agent.exe')[0].ExecutablePath
$nmh = Join-Path $bin 'linor-nmh.exe'
Check 'browsers know the native messaging host' {
    foreach ($name in 'Google\Chrome', 'Microsoft\Edge') {
        $file = (Get-Item "HKLM:\SOFTWARE\$name\NativeMessagingHosts\uz.linor.guard").GetValue('')
        if ((Get-Content -Raw $file | ConvertFrom-Json).path -ne $nmh) { return $false }
    }
    $true
}
# Sends messages like a browser and returns the answers. The agent accepts only a host that a
# program with the name of a browser has started, so a renamed command interpreter plays it.
$browser = Join-Path $work 'chrome.exe'
Copy-Item "$env:SystemRoot\System32\cmd.exe" $browser
function Talk-Nmh {
    param([string]$Exe, [string[]]$Messages, [int]$Answers, [switch]$NoBrowser)
    $info = if ($NoBrowser) { New-Object Diagnostics.ProcessStartInfo $Exe }
        else { New-Object Diagnostics.ProcessStartInfo $browser, "/d /c `"$Exe`"" }
    $info.UseShellExecute = $false; $info.RedirectStandardInput = $true; $info.RedirectStandardOutput = $true
    # With UTF-8 as the encoding of the console .NET would first send a byte order mark.
    $encoding = [Console]::InputEncoding
    [Console]::InputEncoding = New-Object Text.UTF8Encoding $false
    try { $process = [Diagnostics.Process]::Start($info) } finally { [Console]::InputEncoding = $encoding }
    $in = $process.StandardInput.BaseStream; $out = $process.StandardOutput.BaseStream
    try {
        foreach ($message in $Messages) {
            $bytes = [Text.Encoding]::UTF8.GetBytes($message)
            $in.Write([BitConverter]::GetBytes($bytes.Length), 0, 4); $in.Write($bytes, 0, $bytes.Length); $in.Flush()
        }
        $read = {
            param([int]$Count)
            $buffer = New-Object byte[] $Count; $done = 0
            while ($done -lt $Count) {
                $task = $out.ReadAsync($buffer, $done, $Count - $done)
                if (-not $task.Wait(10000)) { throw 'no answer' }
                if ($task.Result -eq 0) { throw 'closed' }
                $done += $task.Result
            }
            , $buffer
        }
        for ($i = 0; $i -lt $Answers; $i++) {
            $length = [BitConverter]::ToInt32((& $read 4), 0)
            [Text.Encoding]::UTF8.GetString((& $read $length))
        }
        $in.Close()
        if (-not $process.WaitForExit(5000)) { 'still running' }
    } finally { if (-not $process.HasExited) { $process.Kill() } }
}
Check 'extension gets the rules and a decision' {
    $r = Talk-Nmh $nmh @('{"t":"hello","ext_ver":"1"}', "{`"t`":`"check`",`"rid`":`"$([Guid]::NewGuid())`",`"host`":`"example.com`",`"path`":`"/`"}") 2
    Write-Host ($r -join "`n")
    @($r).Count -eq 2 -and $r[0] -match '"t":"rules"' -and $r[1] -match '"action":"allow"'
}
Check 'agent refuses the host that no browser has started' {
    $r = try { Talk-Nmh $nmh @('{"t":"hello","ext_ver":"1"}') 1 -NoBrowser } catch { "refused: $($_.Exception.Message)" }
    Write-Host $r
    $r -match 'refused'
}
Check 'a copy of the host outside its directory finds no agent' {
    Copy-Item $nmh "$work\linor-nmh.exe"
    (Talk-Nmh "$work\linor-nmh.exe" @() 1) -match 'agent_down'
}
Check 'agent refuses a copy of the host' {
    Copy-Item "$bin\nmh-pipe.txt" $work
    $r = try { Talk-Nmh "$work\linor-nmh.exe" @('{"t":"hello","ext_ver":"1"}') 1 } catch { "refused: $($_.Exception.Message)" }
    Write-Host $r
    $r -match 'refused'
}

# ---- an ordinary user (table of Stage 1.10) ----
$password = 'Aa1!' + [Guid]::NewGuid().ToString('N')
$secure = ConvertTo-SecureString $password -AsPlainText -Force
New-LocalUser 'Student' -Password $secure -PasswordNeverExpires | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'Student' -ErrorAction SilentlyContinue
$script:student = New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\Student", $secure)
Check 'student is an ordinary interactive user' {
    (As-Student "[Security.Principal.WindowsIdentity]::GetCurrent().Groups.Value -join ' '") -match 'S-1-5-4( |$)'
}
Check 'student cannot read the state directory' { (As-Student "(Get-ChildItem '$data\state' -ErrorAction Stop).Count") -match '^ERROR' }
$helperPid = (Get-Program 'linor-helper.exe')[0].ProcessId
Check 'student cannot stop the helper' {
    (As-Student "Stop-Process -Id $helperPid -Force -ErrorAction Stop; 'stopped'") -match '^ERROR' -and (Get-Process -Id $helperPid)
}
$ui = (Get-Program 'linor-student-ui.exe')[0]
$pipe = ($ui.CommandLine -replace '.*--pipe\s+"?([^"\s]+)"?.*', '$1') -replace '^\\\\\.\\pipe\\', ''
Check 'student cannot open a server on the pipe of the UI' {
    (As-Student "`$p = [System.IO.Pipes.NamedPipeServerStream]::new('$pipe','InOut',254); 'opened'") -match '^ERROR'
}
# The same rights as the UI asks for (0x12018b); a second copy of the UI itself would end at once.
Check 'agent disconnects another program on the pipe of the UI' {
    $r = As-Student "`$p = [System.IO.Pipes.NamedPipeClientStream]::new('.','$pipe',[System.IO.Pipes.PipeAccessRights]0x12018b,[System.IO.Pipes.PipeOptions]::Asynchronous,[System.Security.Principal.TokenImpersonationLevel]::Identification,[System.IO.HandleInheritability]::None); `$p.Connect(5000); `$t = `$p.ReadAsync((New-Object byte[] 64),0,64); if (`$t.Wait(5000)) { 'read ' + `$t.Result } else { 'still open' }"
    $t = Wait-For { (& $logs) -match 'unexpected process on the pipe' } 5
    $null -ne $t -and $r -notmatch 'still open|read [1-9]' -and (Get-Process -Id $ui.ProcessId)
}

# ---- recovery ----
Stop-Process -Id (Get-Program 'linor-student-ui.exe')[0].ProcessId -Force
$t = Wait-For { $n = Get-Program 'linor-student-ui.exe'; $n.Count -eq 1 -and $n[0].ProcessId -ne $ui.ProcessId } 15
Check "UI starts again ($t s)" { $null -ne $t -and $t -le 3 }

# Somebody occupies the name of the stop event while the service is not running.
Stop-Service LinorAgent
Check 'service stops the agent, the helper and the UI' { -not (Get-Process 'linor-agent', 'linor-helper', 'linor-student-ui' -ErrorAction SilentlyContinue) }
$squatter = New-Object Threading.EventWaitHandle $true, 'ManualReset', 'Global\LinorAgentStop'
Start-Service LinorAgent
$t = Wait-For { $n = Get-Program 'linor-agent.exe'; $n.Count -eq 1 -and $n[0].CommandLine -match 'LinorAgentStop-[0-9a-f]{32}' } 30
Check "agent runs although its stop event is occupied ($t s)" { $null -ne $t }
Stop-Service LinorAgent
Check 'service still stops the agent' { -not (Get-Process 'linor-agent' -ErrorAction SilentlyContinue) }
$squatter.Dispose()
Start-Service LinorAgent
$t = Wait-For { (Get-Program 'linor-helper.exe').Count -eq 1 -and (Get-Program 'linor-student-ui.exe').Count -eq 1 } 30
Check "service starts again ($t s)" { $null -ne $t }
$t = Wait-For { (Call 'status.get') -match 'status.get:' } 30
$r = Call 'lesson.claim' $lesson
Check 'lesson starts after the restart' { $r -match 'lesson.claim:' -and $r -notmatch 'error' }

Start-Sleep 20
$names = 'linor-launcher', 'linor-agent', 'linor-helper', 'linor-student-ui'
$cpu = { (Get-Process $names | Measure-Object CPU -Sum).Sum }
$before = & $cpu; Start-Sleep 20
$load = [Math]::Round((((& $cpu) - $before) / 20 / [Environment]::ProcessorCount) * 100, 2)
# The web view of the UI runs in its own processes.
$all = @(Get-CimInstance Win32_Process)
$ids = @(Get-Process $names | ForEach-Object Id)
do { $more = @($all | Where-Object { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | ForEach-Object ProcessId); $ids += $more } while ($more)
$private = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $ids -contains $_.IDProcess } |
    ForEach-Object { [pscustomobject]@{ Name = $_.Name; MB = [Math]::Round($_.WorkingSetPrivate / 1MB, 1) } }
$private | Format-Table -AutoSize | Out-String | Write-Host
$mb = ($private | Measure-Object MB -Sum).Sum
Check "idle: $mb MB private memory (limit 150), processor $load % (limit 2)" { $mb -lt 150 -and $load -lt 2 }

$t0 = [Diagnostics.Stopwatch]::StartNew()
$r = Call 'lesson.renew' $lesson
$r = Call 'lock.set' '{"on":true,"text":"TTL"}'
$t = Wait-For { [Desk]::Input() -ne 'Default' } 5
Check 'locked before the teacher disappears' { $null -ne $t }
$t = Wait-For { [Desk]::Input() -eq 'Default' } 140
Check "opens by itself without the teacher ($([Math]::Round($t0.Elapsed.TotalSeconds)) s, limit 125)" { $null -ne $t -and $t0.Elapsed.TotalSeconds -le 126 }

# ---- internet rules (Phase 2) ----
$roomDoc = [IO.File]::ReadAllText($room) | ConvertFrom-Json
$roomId = ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($roomDoc.payload_b64)) | ConvertFrom-Json).room_id
function Put-Policy {
    param([int]$Serial, [string]$Json)
    $file = Join-Path $work 'policy.json'
    [IO.File]::WriteAllText($file, $Json)
    $signed = (Run $xtask @('dev', 'policy', '--org', $org, '--file', $file, '--room', $roomId, '--serial', "$Serial")).Trim()
    $r = Call 'policy.put' "{`"doc`":$signed}" 'admin'
    Write-Host $r
    return ($r -match 'policy.put:' -and $r -notmatch 'error')
}
# "index: servers" of every adapter that is up.
function Get-Dns {
    param([string]$Family)
    $up = @(Get-NetAdapter | Where-Object Status -eq 'Up' | ForEach-Object ifIndex)
    return (Get-DnsClientServerAddress -AddressFamily $Family | Where-Object { $up -contains $_.InterfaceIndex -and $_.ServerAddresses } |
        Sort-Object InterfaceIndex | ForEach-Object { "$($_.InterfaceIndex): $($_.ServerAddresses -join ' ')" }) -join '; '
}
function Test-Proxied { $d = Get-Dns 'IPv4'; $d -and -not (($d -split '; ') | Where-Object { $_ -notmatch ': 127\.0\.0\.1$' }) }
function Resolve { param([string]$Name) , @(Resolve-DnsName $Name -Type A -DnsOnly -ErrorAction Stop | Where-Object { $_.Type -eq 'A' } | ForEach-Object IPAddress) }

$script:dnsBefore = Get-Dns 'IPv4'
Write-Host "DNS before: $script:dnsBefore | $(Get-Dns 'IPv6')"
Check 'policy is accepted' { Put-Policy 1 '{"guard":{"block":["example.com"]}}' }
$t = Wait-For { Test-Proxied } 40
Write-Host "DNS now: $(Get-Dns 'IPv4') | $(Get-Dns 'IPv6')"
Check "every adapter uses the proxy ($t s, limit 30)" { $null -ne $t -and $t -le 32 }
Check 'a blocked site has no address' { $r = Resolve 'www.example.com'; Write-Host "      $r"; "$r" -eq '0.0.0.0' }
Check 'another site has its address' { $r = Resolve 'github.com'; Write-Host "      $r"; $r.Count -gt 0 -and "$r" -notmatch '0\.0\.0\.0' }
Check 'Google answers with the address of the safe search' {
    $g = Resolve 'www.google.com'; $f = Resolve 'forcesafesearch.google.com'; Write-Host "      $g, $f"; $g.Count -gt 0 -and "$g" -eq "$f"
}
$r = Call 'lesson.claim' $lesson
$r = Call 'guard.lesson.apply' '{"layer":{"block":["wikipedia.org"]}}'
Write-Host $r
$t = Wait-For { "$(Resolve 'www.wikipedia.org')" -eq '0.0.0.0' } 10
Check "a lesson layer closes a site ($t s)" { $null -ne $t }
$r = Call 'guard.lesson.clear'
$t = Wait-For { "$(Resolve 'www.wikipedia.org')" -ne '0.0.0.0' } 15
Check "clearing the layer opens it ($t s)" { $null -ne $t }
$note = Start-Process notepad.exe -PassThru
$t = Wait-For { (Call 'guard.now') -match 'notepad' } 10
Write-Host (Call 'guard.now')
Check "the active program is reported ($t s)" { $null -ne $t }
Stop-Process -Id $note.Id -Force -ErrorAction SilentlyContinue
Check 'the log holds the refused site with its reason' {
    $r = Call 'log.pull' '{"after_id":0,"limit":5000}'
    $r -match 'dns_block' -and $r -match 'www\.example\.com' -and $r -match 'layer_on'
}

$index = [int](($script:dnsBefore -split ':')[0])
Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses '8.8.8.8'
$t = Wait-For { Test-Proxied } 40
Check "a DNS server set by hand is replaced ($t s, limit 30)" { $null -ne $t -and $t -le 32 }
Check 'encrypted DNS of the browsers is off' {
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Google\Chrome').DnsOverHttpsMode -eq 'off' -and
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Edge').DnsOverHttpsMode -eq 'off' -and
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Mozilla\Firefox\DNSOverHTTPS').Enabled -eq 0
}
Check 'private windows, guests and the proxy settings are closed' {
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Google\Chrome').IncognitoModeAvailability -eq 1 -and
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Edge').InPrivateModeAvailability -eq 1 -and
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Edge').BrowserGuestModeEnabled -eq 0 -and
    (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings').ProxySettingsPerUser -eq 0
}
Check 'DNS over TLS is blocked in the firewall' {
    $t = Wait-For { @(Get-NetFirewallRule -Name 'Linor Block DoT*' -ErrorAction SilentlyContinue).Count -eq 2 } 60
    $null -ne $t -and -not (Test-NetConnection 1.1.1.1 -Port 853 -InformationLevel Quiet -WarningAction SilentlyContinue)
}
# fw_dns_trick_ok (Stage 0.7, point 9); only measured here.
foreach ($protocol in 'UDP', 'TCP') {
    New-NetFirewallRule -Name "Linor Trial $protocol" -DisplayName "Linor Trial $protocol" -Direction Outbound -Action Block `
        -Protocol $protocol -RemotePort 53 -LocalPort @('1-52999', '53016-65535') | Out-Null
}
$ask = { param([string]$Name, [hashtable]$More) try { [bool](Resolve-DnsName $Name -Type A -DnsOnly -QuickTimeout -ErrorAction Stop @More) } catch { $false } }
$proxied = & $ask "a$(Get-Random).github.io" @{}
$local = & $ask 'github.com' @{ Server = '127.0.0.1' }
$direct = & $ask 'github.com' @{ Server = '8.8.8.8' }
$directTcp = & $ask 'github.com' @{ Server = '8.8.8.8'; TcpOnly = $true }
Remove-NetFirewallRule -Name 'Linor Trial *'
$free = & $ask 'github.com' @{ Server = '8.8.8.8' }
Write-Host "MEASURE fw_dns_trick: through the proxy $proxied, 127.0.0.1 $local, 8.8.8.8 udp $direct tcp $directTcp, 8.8.8.8 without the rules $free"
Check 'a forbidden program is closed' {
    $null = Put-Policy 2 '{"guard":{"block":["example.com"]},"apps":{"deny_exe":["notepad.exe"]}}'
    $note = Start-Process notepad.exe -PassThru
    $t = Wait-For { $note.HasExited } 6
    Write-Host "      $t s"
    # The agent writes the event after it has closed the program.
    $null -ne $t -and $null -ne (Wait-For { (Call 'log.pull' '{"after_id":0,"limit":5000}') -match 'app_block' } 10)
}
Check 'a category list blocks its sites' {
    [IO.File]::WriteAllText("$work\list.txt", "wikipedia.org`n||poki.com^`n")
    Run $xtask @('build-lists', '--in', "$work\list.txt", '--out', "$work\list.fst") | Write-Host
    $r = Run $xtask @('dev', 'put-list', '--org', $org, '--addr', '127.0.0.1:47801', '--agent', $script:pk, '--name', 'trial', '--file', "$work\list.fst")
    Write-Host $r
    $null = Put-Policy 3 '{"guard":{"block":["example.com"],"categories":{"trial":"hard"}}}'
    $null -ne (Wait-For { "$(Resolve 'www.wikipedia.org')" -eq '0.0.0.0' } 15)
}
$null = Put-Policy 4 '{"guard":{"block":["example.com"]}}'
Check 'watchdog task exists and runs as SYSTEM' { (Get-ScheduledTask 'LinorWatchdog').Principal.UserId -eq 'SYSTEM' }

$launcher = "$install\linor-launcher.exe"
Stop-Service LinorAgent
Run $launcher @('watchdog') | Write-Host
Check 'fail_mode closed: the watchdog starts the service and leaves the DNS alone' {
    (Get-Service LinorAgent).Status -eq 'Running' -and (Test-Proxied)
}
$t = Wait-For { (Call 'status.get') -match 'status.get:' } 30
Check 'policy with fail_mode open' { Put-Policy 5 '{"guard":{"block":["example.com"],"fail_mode":"open"}}' }
Set-Service LinorAgent -StartupType Disabled
Stop-Service LinorAgent
Run $launcher @('watchdog') | Write-Host
Check 'a fresh heartbeat keeps the DNS' { Test-Proxied }
[IO.File]::WriteAllText("$data\tmp\heartbeat", '1')
Run $launcher @('watchdog') | Write-Host
Check "fail_mode open: the old DNS is back ($(Get-Dns 'IPv4'))" { (Get-Dns 'IPv4') -eq $script:dnsBefore }
Set-Service LinorAgent -StartupType Automatic
Start-Service LinorAgent
$t = Wait-For { Test-Proxied } 40
Check "the proxy is used again ($t s)" { $null -ne $t }

# ---- installation over an older version (H07-02) ----
$good = (Get-Content "$data\current.txt" -Raw).Trim()
$identity = (Get-FileHash "$data\state\identity.key").Hash
Stop-Service LinorAgent
# The same programs under an older number: no older release is at hand here.
Rename-Item "$data\bin\$good" '0.0.1'
[IO.File]::WriteAllText("$data\current.txt", '0.0.1')
Start-Service LinorAgent
$t = Wait-For { @(Get-Program 'linor-agent.exe' | ForEach-Object { $_ } | Where-Object { $_.ExecutablePath -match '\\0\.0\.1\\' }).Count -eq 1 } 30
Check "the older version runs ($t s)" { $null -ne $t }
$code = Install-Student
Check "installation over a running version (exit code $code)" { $code -eq 0 -or $code -eq 3010 }
Check 'the new version is current and the old one is kept' {
    (Get-Content "$data\current.txt" -Raw).Trim() -eq $good -and (Get-Content "$data\previous.txt" -Raw).Trim() -eq '0.0.1' -and
    (Get-Program 'linor-agent.exe')[0].ExecutablePath -match [regex]::Escape("\$good\")
}
Check 'the key, the room and the approval are kept' {
    $t = Wait-For { (Call 'status.get') -match '"active"' } 30
    $null -ne $t -and (Get-FileHash "$data\state\identity.key").Hash -eq $identity
}
Check 'one service and one set of firewall rules' {
    @(Get-Service LinorAgent).Count -eq 1 -and
    $null -ne (Wait-For { @(Get-NetFirewallRule -Name 'Linor LAN', 'Linor Discovery' -ErrorAction SilentlyContinue).Count -eq 2 } 60)
}
Remove-Item "$data\previous.txt"
$t = Wait-For { Test-Proxied } 40
Check "the proxy is used after the installation ($t s)" { $null -ne $t }

# ---- freezing: Windows Server has no UWF, so only the parts around it ----
$freeze = Call 'freeze.get' '{}' 'admin'
Write-Host $freeze
Check 'freeze.get without UWF' { $freeze -match '"current":\s*"unavailable"' -and $freeze -match '"disk_free_mb":\s*[1-9]' }
$rules = @((Get-Acl 'C:\LinorData').Access | Where-Object { $_.IdentityReference.Value -eq 'BUILTIN\Users' })
Check 'the folder of the students belongs to the administrators' {
    (Get-Acl 'C:\LinorData').Owner -eq 'BUILTIN\Administrators' -and $rules.Count -eq 2
}
Check 'a student can use the folder' { (As-Student "Set-Content 'C:\LinorData\a.txt' x; Get-Content 'C:\LinorData\a.txt'") -match 'x' }
Check 'a student cannot delete or rename the folder' {
    (As-Student "Rename-Item 'C:\LinorData' 'X' -ErrorAction Stop") -match '^ERROR' -and (Test-Path 'C:\LinorData\a.txt')
}
Run $launcher @('maintenance') | Write-Host
$t = Wait-For { -not (Test-Path "$data\tmp\maintenance.request") -and (& $logs) -match 'no maintenance' } 60
Check "a computer that is not frozen refuses maintenance ($t s)" { $null -ne $t }

# ---- programs from the administrator (Phase 10) ----
$null = Call 'lesson.release'
$msi = Join-Path $work 'trial.msi'
& (Join-Path $PSScriptRoot 'trial-msi.ps1') -Out $msi
# Not "Linor ...": the agent never removes a program of that name.
$soft = @('dev', 'soft', '--org', $org, '--addr', '127.0.0.1:47801', '--agent', $script:pk, '--name', 'Trial Program')
function Get-Trial {
    $list = Call 'soft.list' '{}' 'admin'
    $list = $list.Substring($list.IndexOf('soft.list:') + 10) | ConvertFrom-Json
    , @($list.programs | Where-Object { $_.name -eq 'Trial Program' })
}
$r = Run $xtask ($soft + @('--file', $msi)); Write-Host $r
Check 'an MSI is installed by an order' { $r -match '"state":"done"' -and (Get-ItemProperty 'HKLM:\SOFTWARE\TrialProgram').Installed -eq 'yes' }
$trial = Get-Trial
Check 'the program is in the list with its version' { $trial.Count -eq 1 -and $trial[0].version -eq '1.2.3' -and $trial[0].removal -eq 'msi' }
if ($trial.Count -eq 1) {
    $r = Run $xtask ($soft + @('--remove', $trial[0].key)); Write-Host $r
    Check 'an order removes it' { $r -match '"state":"done"' -and (Get-Trial).Count -eq 0 -and -not (Test-Path 'HKLM:\SOFTWARE\TrialProgram') }
}

# ---- restrictions of Windows (Phase 11): here only the one of the whole computer ----
$consent = { (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System').ConsentPromptBehaviorUser }
$consentBefore = & $consent
Check 'policy with a restriction' { Put-Policy 6 '{"guard":{"block":["example.com"]},"windows":{"installs_locked":true}}' }
$t = Wait-For { (& $consent) -eq 0 } 30
Check "a student is not asked for the password of an administrator ($t s)" { $null -ne $t }
$null = Put-Policy 7 '{"guard":{"block":["example.com"]}}'
$t = Wait-For { (& $consent) -eq $consentBefore } 30
Check "the value from before is back ($t s)" { $null -ne $t }
$null = Put-Policy 8 '{"guard":{"block":["example.com"]},"windows":{"installs_locked":true}}'
$null = Wait-For { (& $consent) -eq 0 } 30

# ---- rollback: a version whose agent ends at once gives way to the previous one ----
$good = (Get-Content "$data\current.txt" -Raw).Trim()
Stop-Service LinorAgent
New-Item -ItemType Directory "$data\bin\99.0.0" | Out-Null
Copy-Item "$env:SystemRoot\System32\whoami.exe" "$data\bin\99.0.0\linor-agent.exe"
[IO.File]::WriteAllText("$data\previous.txt", $good)
[IO.File]::WriteAllText("$data\current.txt", '99.0.0')
Start-Service LinorAgent
$t = Wait-For { (Get-Content "$data\current.txt" -Raw).Trim() -eq $good -and (Get-Program 'linor-agent.exe').Count -eq 1 } 60
Check "a crashing version is replaced by the previous one ($t s, limit 60)" { $null -ne $t }
Check 'the crashing version is remembered' {
    (Get-Content "$data\state\counters.json" -Raw) -match '"bad_versions":\["99\.0\.0"\]' -and
    (& $logs) -match 'rollback' -and -not (Test-Path "$data\previous.txt")
}
Check 'the agent answers after the rollback' { (Call 'status.get') -match '"active"' }

# A program that Windows cannot start at all gives way after five minutes (V06C-03, H07-04).
Stop-Service LinorAgent
New-Item -ItemType Directory "$data\bin\99.0.1" | Out-Null
[IO.File]::WriteAllText("$data\bin\99.0.1\linor-agent.exe", 'damaged')
[IO.File]::WriteAllText("$data\previous.txt", $good)
[IO.File]::WriteAllText("$data\current.txt", '99.0.1')
Start-Service LinorAgent
Start-Sleep 60
Check 'a program that does not start is not given up at once' { (Get-Content "$data\current.txt" -Raw).Trim() -eq '99.0.1' }
$t = Wait-For { (Get-Content "$data\current.txt" -Raw).Trim() -eq $good -and (Get-Program 'linor-agent.exe').Count -eq 1 } 330
Check "a damaged program is replaced by the previous one ($t s, limit 330)" { $null -ne $t }
} catch {
    $script:failed++
    Write-Host "FAIL  script stopped: $($_ | Out-String)"
} finally {
    & $logs | ForEach-Object { $_ -split "`n" } | Where-Object { $_ -match 'WARN|ERROR' } | Select-Object -First 60 | Write-Host
    Copy-Item "$data\logs" (Join-Path $out 'logs') -Recurse -ErrorAction Continue
}

# ---- removal ----
$names = 'linor-launcher', 'linor-agent', 'linor-helper', 'linor-student-ui'
Run $setup @('uninstall') | Write-Host
$code = $LASTEXITCODE
Check "removal reports success (exit code $code)" { $code -eq 0 }
Check 'removal leaves no service, program, data or rule' {
    -not (Get-Service LinorAgent -ErrorAction SilentlyContinue) -and -not (Test-Path $install) -and
    -not (Test-Path $data) -and -not (Get-Process $names -ErrorAction SilentlyContinue) -and
    -not (Get-NetFirewallRule -Name 'Linor*' -ErrorAction SilentlyContinue)
}
Check "removal restores the DNS ($(Get-Dns 'IPv4'))" { (Get-Dns 'IPv4') -eq $script:dnsBefore }
Check 'removal gives the restrictions back' { (& $consent) -eq $consentBefore }
Check 'removal leaves no task and no browser policy' {
    -not (Get-ScheduledTask 'LinorWatchdog' -ErrorAction SilentlyContinue) -and
    -not (Get-NetFirewallRule -Name 'Linor*' -ErrorAction SilentlyContinue) -and
    -not (Test-Path 'HKLM:\SOFTWARE\Google\Chrome\NativeMessagingHosts\uz.linor.guard') -and
    -not (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Google\Chrome' -ErrorAction SilentlyContinue | Where-Object { $_.PSObject.Properties['DnsOverHttpsMode'] })
}

# ---- the application of the teacher (H07-03) ----
$teacher = @(Get-ChildItem (Join-Path $root 'dist\teacher') -Filter *.exe)
Check 'there is one teacher package' { $teacher.Count -eq 1 }
if ($teacher.Count -eq 1) {
    $process = Start-Process $teacher[0].FullName -ArgumentList '/S' -PassThru
    Check 'the teacher package installs' { $process.WaitForExit(180000) -and $process.ExitCode -eq 0 }
    $exe = Get-ChildItem "$env:ProgramFiles\Linor Teacher" -Filter linor-teacher.exe -ErrorAction SilentlyContinue
    Check 'the program is in Program Files' { $null -ne $exe }
    Check 'the rule of the firewall is for UDP only' {
        $rule = Get-NetFirewallRule -DisplayName 'Linor Teacher'
        @($rule).Count -eq 1 -and ($rule | Get-NetFirewallPortFilter).Protocol -eq 'UDP'
    }
    if ($exe) {
        $process = Start-Process $exe.FullName -PassThru
        Start-Sleep 15
        Save-Screen 'teacher'
        Check 'the application still runs after 15 s and has a window' {
            $process.Refresh(); -not $process.HasExited -and $process.MainWindowHandle -ne [IntPtr]::Zero
        }
        Check 'the application made its database' { Test-Path "$env:LOCALAPPDATA\Linor\Teacher\teacher.sqlite" }
        Copy-Item "$env:LOCALAPPDATA\Linor\Teacher\logs" (Join-Path $out 'teacher-logs') -Recurse -ErrorAction SilentlyContinue
        if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
        Start-Process (Join-Path $exe.DirectoryName 'uninstall.exe') -ArgumentList '/S' -Wait
        # The remover goes on in a copy of itself.
        $t = Wait-For { -not (Test-Path $exe.FullName) } 60
        Check "the application is removed with its rule ($t s)" {
            $null -ne $t -and -not (Get-NetFirewallRule -DisplayName 'Linor Teacher' -ErrorAction SilentlyContinue)
        }
        Check 'the data of the teacher stay' { Test-Path "$env:LOCALAPPDATA\Linor\Teacher\teacher.sqlite" }
    }
}
Write-Host "failed checks: $script:failed"
exit $script:failed
