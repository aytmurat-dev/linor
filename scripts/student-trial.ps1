# Trials that need more than windows-smoke.ps1, on a disposable Windows machine of GitHub Actions.
# They change the system, so the script refuses to run anywhere else.
#   programs  NSIS and Inno Setup programs are installed, updated and removed by orders (10.8)
#   session   an ordinary user is logged on at the console: the restrictions and the picture of
#             the room (11.8). The pictures of the screen are for a person to look at.
param([Parameter(Mandatory)][ValidateSet('programs', 'session')][string]$Part)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for a disposable GitHub Actions machine.' }
$root = Split-Path -Parent $PSScriptRoot
$setup = Join-Path $root 'dist\student\linor-student-setup.exe'
$xtask = Join-Path $root 'target\debug\xtask.exe'
$out = Join-Path $root 'dist\trial'
$work = Join-Path $env:RUNNER_TEMP 'linor-trial'
$data = 'C:\ProgramData\Linor\Student'
$windowsKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$script:failed = 0
New-Item -ItemType Directory -Force $out, $work | Out-Null

# The test sees the variables of this function, so their names are its own.
function Check {
    param([string]$CheckName, [scriptblock]$Test)
    $detail = ''
    try { $ok = [bool](& $Test) } catch { $ok = $false; $detail = " ($($_.Exception.Message))" }
    if ($ok) { Write-Host "PASS  $CheckName" } else { $script:failed++; Write-Host "FAIL  $CheckName$detail" }
}
# Seconds until the condition holds, or $null.
function Wait-For {
    param([scriptblock]$Test, [double]$Seconds)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Test) { return [Math]::Round($watch.Elapsed.TotalSeconds, 1) }
        Start-Sleep -Milliseconds 300
    }
    return $null
}
# Native programs write to stderr, which must not stop this script.
function Run {
    param([string]$Exe, [string[]]$Arguments)
    $ErrorActionPreference = 'Continue'
    return (& $Exe @Arguments 2>&1 | ForEach-Object { $_.ToString() }) -join "`n"
}
function Call {
    param([string]$Op, [string]$Json = '{}', [string]$Alpn = 'session')
    $file = Join-Path $work 'args.json'
    [IO.File]::WriteAllText($file, $Json)
    return Run $xtask (@('dev', 'call') + $script:agent + @('--alpn', $Alpn, '--op', $Op, '--args', "@$file"))
}

# ---- installation and approval ----
$org = Join-Path $work 'org'
$null = Run $xtask @('dev', 'org-new', '--out', $org)
$room = Join-Path $org 'room.lnrroom'
$edition = (Get-ItemProperty $windowsKey).EditionID
# The installer refuses Windows Server; see windows-smoke.ps1.
Set-ItemProperty $windowsKey EditionID 'Enterprise'
try { Run $setup @('install', '--quiet', '--no-reboot', '--room', $room) | Write-Host; $code = $LASTEXITCODE }
finally { Set-ItemProperty $windowsKey EditionID $edition }
Check "installation (exit code $code)" { $code -eq 0 -or $code -eq 3010 }
$t = Wait-For { Test-Path "$data\state\identity.key" } 30
$pk = (Run $xtask @('dev', 'public-key', '--seed-file', "$data\state\identity.key")).Trim()
$script:agent = @('--org', $org, '--addr', '127.0.0.1:47801', '--agent', $pk)
$t = Wait-For { (Call 'status.get') -match '"pending"' } 30
$doc = (Run $xtask @('dev', 'membership', '--org', $org, '--agent', $pk, '--name', 'PC-01')).Trim()
Check 'approval' { (Call 'membership.put' "{`"doc`":$doc}" 'admin') -notmatch 'error' }

# ---- programs ----
function Get-Trial {
    param([string]$Name)
    $list = Call 'soft.list' '{}' 'admin'
    $list = $list.Substring($list.IndexOf('soft.list:') + 10) | ConvertFrom-Json
    , @($list.programs | Where-Object { $_.name -eq $Name })
}
function Send-Order {
    param([string]$Name, [string[]]$What)
    $r = Run $xtask (@('dev', 'soft') + $script:agent + @('--name', $Name) + $What)
    Write-Host "      $r"
    return $r -match '"state":"done"'
}
function Find-Tool {
    param([string]$Name, [string]$Package, [string[]]$Places)
    $exe = $Places | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $exe) {
        Write-Host "$Name is not here, Chocolatey brings it"
        $null = Run 'choco.exe' @('install', $Package, '-y', '--no-progress')
        $exe = $Places | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    return $exe
}
function Test-Program {
    param([string]$Name, [string]$Removal, [string]$Old, [string]$New, [string]$Folder)
    Check "$Name is installed by an order" { (Send-Order $Name @('--file', $Old)) -and (Test-Path $Folder) }
    Check "$Name is in the list with its version" {
        $p = Get-Trial $Name; Write-Host "      $($p | ConvertTo-Json -Compress)"
        $p.Count -eq 1 -and $p[0].version -eq '1.0' -and $p[0].removal -eq $Removal
    }
    Check "$Name is updated by an order" {
        (Send-Order $Name @('--file', $New)) -and ($p = Get-Trial $Name).Count -eq 1 -and $p[0].version -eq '2.0'
    }
    Check "$Name is removed by an order, and nothing of it stays" {
        $p = Get-Trial $Name
        (Send-Order $Name @('--remove', $p[0].key)) -and (Get-Trial $Name).Count -eq 0 -and -not (Test-Path $Folder)
    }
}
if ($Part -eq 'programs') {
    $x86 = ${env:ProgramFiles(x86)}
    $makensis = Find-Tool 'NSIS' 'nsis' @("$x86\NSIS\makensis.exe")
    $iscc = Find-Tool 'Inno Setup' 'innosetup' @("$x86\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe")
    [IO.File]::WriteAllText("$work\trial.nsi", @'
Name "Trial Nsis"
OutFile "${OUT}"
RequestExecutionLevel admin
InstallDir "$PROGRAMFILES64\Trial Nsis"
!define ROW "Software\Microsoft\Windows\CurrentVersion\Uninstall\TrialNsis"
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
  SetRegView 64
  SetOutPath $INSTDIR
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "${ROW}" "DisplayName" "Trial Nsis"
  WriteRegStr HKLM "${ROW}" "DisplayVersion" "${V}"
  WriteRegStr HKLM "${ROW}" "UninstallString" '"$INSTDIR\uninstall.exe"'
SectionEnd
Section Uninstall
  SetRegView 64
  ; Longer than the first process lives: the uninstaller goes on in a copy of itself.
  Sleep 3000
  DeleteRegKey HKLM "${ROW}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
'@)
    [IO.File]::WriteAllText("$work\trial.iss", @'
[Setup]
AppName=Trial Inno
AppVersion={#V}
UninstallDisplayName=Trial Inno
DefaultDirName={commonpf}\Trial Inno
OutputDir=.
OutputBaseFilename=inno-{#V}
[Files]
Source: "trial.iss"; DestDir: "{app}"
'@)
    foreach ($v in '1.0', '2.0') {
        $null = Run $makensis @("/DV=$v", "/DOUT=$work\nsis-$v.exe", "$work\trial.nsi")
        $null = Run $iscc @("/DV=$v", "$work\trial.iss")
    }
    Test-Program 'Trial Nsis' 'nsis' "$work\nsis-1.0.exe" "$work\nsis-2.0.exe" "$env:ProgramFiles\Trial Nsis"
    Test-Program 'Trial Inno' 'inno' "$work\inno-1.0.exe" "$work\inno-2.0.exe" "$x86\Trial Inno"
}

# ---- a student at the console ----
Add-Type -Namespace Trial -Name Console -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();'
function Get-Console { [int][Trial.Console]::WTSGetActiveConsoleSessionId() }
# The session of the student, or $null.
function Get-StudentSession {
    $line = (Run "$env:SystemRoot\System32\qwinsta.exe" @()) -split "`n" | Where-Object { $_ -match '\sStudent\s+(\d+)\s' }
    if ($line) { [int]([regex]::Match(@($line)[0], '\sStudent\s+(\d+)\s').Groups[1].Value) }
}
# Runs one command line as SYSTEM and returns its output.
function As-System {
    param([string]$Line)
    $file = "$env:ProgramData\trial-system.txt"
    $action = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c $Line > $file 2>&1"
    $null = Register-ScheduledTask -TaskName TrialSystem -Action $action -User 'S-1-5-18' -Force
    Start-ScheduledTask -TaskName TrialSystem
    do { Start-Sleep -Milliseconds 100 } while ((Get-ScheduledTask TrialSystem).State -ne 'Ready')
    return "$([IO.File]::ReadAllText($file).Trim()) (exit code $((Get-ScheduledTaskInfo TrialSystem).LastTaskResult))"
}
# Only SYSTEM may bring the session of another user to the console.
function Move-ToConsole {
    param([int]$Id)
    foreach ($line in "tscon.exe $Id /dest:console", "tsdiscon.exe $(Get-Console) & tscon.exe $Id /dest:console") {
        Write-Host "      $line -> $(As-System $line)"
        $t = Wait-For { (Get-Console) -eq $Id } 8
        if ($null -ne $t) { return $t }
        Write-Host (Run "$env:SystemRoot\System32\qwinsta.exe" @())
    }
}
# Runs PowerShell text on the desktop of the student and returns what it gave.
function In-Session {
    param([string]$Code, [int]$Seconds = 60)
    $base = "C:\Users\Public\trial-$([Guid]::NewGuid().ToString('N'))"
    $full = "try { `$r = & { $Code } } catch { `$r = 'ERROR ' + `$_.Exception.Message }; [IO.File]::WriteAllText('$base.part', [string]`$r); Move-Item '$base.part' '$base.txt'"
    [IO.File]::WriteAllText("$base.ps1", $full)
    $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File $base.ps1"
    $who = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\Student" -LogonType Interactive
    $null = Register-ScheduledTask -TaskName TrialStudent -Action $action -Principal $who -Force
    Start-ScheduledTask -TaskName TrialStudent
    if ($null -eq (Wait-For { Test-Path "$base.txt" } $Seconds)) { throw 'no answer from the session' }
    $text = [IO.File]::ReadAllText("$base.txt")
    Write-Host "      student: $text"
    return $text
}
$shot = @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$a = [Windows.Forms.SystemInformation]::VirtualScreen
$i = New-Object Drawing.Bitmap $a.Width, $a.Height
[Drawing.Graphics]::FromImage($i).CopyFromScreen($a.Location, [Drawing.Point]::Empty, $a.Size)
'@
function Save-Session {
    param([string]$Name, [string]$Before = '')
    $file = "C:\Users\Public\$Name.png"
    $r = In-Session "$Before; $shot; `$i.Save('$file'); `$p = `$i.GetPixel(`$a.Width - 40, 40); `"`$(`$p.R),`$(`$p.G),`$(`$p.B)`""
    Copy-Item $file $out -ErrorAction SilentlyContinue
    return $r
}
$policies = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Policies'
$places = @(
    @("$policies\ActiveDesktop", 'NoChangingWallPaper'), @("$policies\Explorer", 'NoThemesTab'),
    @("$policies\System", 'Wallpaper'), @("$policies\System", 'WallpaperStyle'),
    @("$policies\Explorer", 'SettingsPageVisibility'), @("$policies\Explorer", 'RestrictCpl'),
    @("$policies\System", 'DisableChangePassword'), @('SOFTWARE\Policies\Microsoft\WindowsStore', 'RemoveWindowsStore')
)
# How many of the values of the student are set.
function Get-Set {
    param([string]$Hive)
    @($places | Where-Object {
        $key = Get-Item "Registry::HKEY_USERS\$Hive\$($_[0])" -ErrorAction SilentlyContinue
        $key -and $null -ne $key.GetValue($_[1])
    }).Count
}
$consent = { (Get-ItemProperty "HKLM:\$policies\System").ConsentPromptBehaviorUser }
function Put-Policy {
    param([int]$Serial, [string]$Json)
    $file = Join-Path $work 'policy.json'
    [IO.File]::WriteAllText($file, $Json)
    $id = ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(([IO.File]::ReadAllText($room) | ConvertFrom-Json).payload_b64)) | ConvertFrom-Json).room_id
    $signed = (Run $xtask @('dev', 'policy', '--org', $org, '--file', $file, '--room', $id, '--serial', "$Serial")).Trim()
    $r = Call 'policy.put' "{`"doc`":$signed}" 'admin'
    if ($r -match 'error') { Write-Host $r }
    return $r -notmatch 'error'
}
$all = '{"windows":{"wallpaper_locked":true,"settings_limited":true,"password_locked":true,"store_off":true,"installs_locked":true}}'
if ($Part -eq 'session') { try {
    $password = 'Aa1!' + [Guid]::NewGuid().ToString('N')
    New-LocalUser 'Student' -Password (ConvertTo-SecureString $password -AsPlainText -Force) -PasswordNeverExpires | Out-Null
    foreach ($group in 'S-1-5-32-545', 'S-1-5-32-555') { Add-LocalGroupMember -SID $group -Member 'Student' -ErrorAction SilentlyContinue }
    $sid = (Get-LocalUser 'Student').SID.Value
    $admin = Get-Console
    $adminSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    # A remote desktop to this computer itself makes the session, and then it comes to the console.
    Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server' fDenyTSConnections 0
    $null = New-Item 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' -Force
    Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' DisablePrivacyExperience 1 -Type DWord
    $null = New-Item 'HKCU:\Software\Microsoft\Terminal Server Client' -Force
    Set-ItemProperty 'HKCU:\Software\Microsoft\Terminal Server Client' AuthenticationLevelOverride 0 -Type DWord
    $null = Run 'cmdkey.exe' @('/generic:TERMSRV/127.0.0.2', "/user:$env:COMPUTERNAME\Student", "/pass:$password")
    Start-Service TermService
    Start-Process mstsc.exe -ArgumentList '/v:127.0.0.2', '/w:1280', '/h:800'
    $t = Wait-For { $null -ne (Get-StudentSession) } 60
    Start-Sleep 5
    if ($null -eq $t) {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        Invoke-Expression $shot; $i.Save("$out\no-session.png")
        throw 'the student is not logged on; see no-session.png'
    }
    $id = Get-StudentSession
    Write-Host (Run "$env:SystemRoot\System32\qwinsta.exe" @())
    if ($null -eq (Move-ToConsole $id)) { throw 'the student is not at the console' }
    Check 'the student UI runs in it as the student' {
        $null -ne (Wait-For { @(Get-Process linor-student-ui -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $id }).Count -eq 1 } 40)
    }
    $null = Wait-For { @(Get-Process explorer -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $id }).Count -ge 1 } 60
    Start-Sleep 10
    $pixel = Save-Session '1-before'
    $consentBefore = & $consent
    Check 'nothing is set before the policy' { (Get-Set $sid) -eq 0 }

    # The picture of the room.
    Add-Type -AssemblyName System.Drawing
    $picture = New-Object Drawing.Bitmap 1280, 800
    $paint = [Drawing.Graphics]::FromImage($picture)
    $paint.Clear([Drawing.Color]::Magenta)
    $picture.Save("$work\room.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
    $lesson = "{`"lesson_id`":`"$([Guid]::NewGuid())`",`"owner_name`":`"Trial`"}"
    $null = Call 'lesson.claim' $lesson
    Check 'the picture is accepted' { $r = Run $xtask (@('dev', 'wallpaper') + $script:agent + @('--file', "$work\room.jpg")); Write-Host "      $r"; $r -match 'wallpaper.set:' }
    Start-Sleep 5
    $now = "Add-Type -Namespace T -Name W -MemberDefinition '[DllImport(`"user32.dll`", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfoW(uint a, uint b, System.Text.StringBuilder c, uint d);'; `$b = New-Object Text.StringBuilder 1024; `$null = [T.W]::SystemParametersInfoW(0x73, 1024, `$b, 0); [string]`$b"
    Check 'the picture of the room is on the desktop' { (In-Session $now) -match '\\public\\wallpaper-[0-9a-f]{64}\.jpg' }
    $pixel = Save-Session '2-picture'
    Check "the screen shows it (colour $pixel)" { $r, $g, $b = [int[]]($pixel -split ','); $r -gt 230 -and $g -lt 40 -and $b -gt 230 }

    # The restrictions, without a new logon.
    Check 'policy with every restriction' { Put-Policy 1 $all }
    $t = Wait-For { (Get-Set $sid) -eq $places.Count } 30
    Check "every value of the student is set ($t s; $(Get-Set $sid) of $($places.Count))" { $null -ne $t }
    Check 'the student cannot take a restriction away' {
        (In-Session "Set-ItemProperty 'HKCU:\$policies\Explorer' RestrictCpl 0 -ErrorAction Stop; 'changed'") -match '^ERROR'
    }
    Check 'a program that asks for the rights of an administrator is refused without a question' {
        $r = In-Session "`$w = [Diagnostics.Stopwatch]::StartNew(); try { Start-Process whoami.exe -Verb RunAs -ErrorAction Stop; 'started' } catch { 'refused ' + `$w.Elapsed.TotalSeconds + ' ' + `$_.Exception.Message }" 90
        $r -match '^refused' -and -not (Get-Process consent -ErrorAction SilentlyContinue)
    }
    $own = "$($now -replace '; \[string\]\$b$', ''); `$p = New-Object Text.StringBuilder 'C:\Windows\Web\Wallpaper\Windows\img0.jpg'; `$null = [T.W]::SystemParametersInfoW(0x14, 0, `$p, 3); Start-Sleep 2; `$null = [T.W]::SystemParametersInfoW(0x73, 1024, `$b, 0); [string]`$b"
    $null = In-Session $own
    $pixel = Save-Session '3-own-picture'
    Check "a program of the student cannot take the picture away (colour $pixel)" { $r, $g, $b = [int[]]($pixel -split ','); $r -gt 230 -and $g -lt 40 -and $b -gt 230 }
    $null = Save-Session '3-settings-network' "Start-Process ms-settings:network; Start-Sleep 7"
    $null = Save-Session '4-settings-display' "Start-Process ms-settings:display; Start-Sleep 5"
    $null = Save-Session '5-control-panel' "Get-Process SystemSettings -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Process control.exe; Start-Sleep 5"
    $null = Save-Session '6-background' "Start-Process ms-settings:personalization-background; Start-Sleep 5"

    # Pages of the old control panel, each with its own way in.
    $close = "Get-Process SystemSettings, control, rundll32 -ErrorAction SilentlyContinue | Stop-Process -Force; (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { `$_.Quit() }; Start-Sleep 1"
    $n = 0
    foreach ($line in "control.exe '/name Microsoft.ProgramsAndFeatures'", "control.exe '/name Microsoft.NetworkAndSharingCenter'", "control.exe 'ncpa.cpl'", "control.exe 'timedate.cpl'", "rundll32.exe 'shell32.dll,Control_RunDLL inetcpl.cpl'", "explorer.exe 'shell:::{7007ACC7-3202-11D1-AAD2-00805FC1270E}'") {
        $n++
        Write-Host "      panel-$n is $line"
        $null = Save-Session "panel-$n" "$close; Start-Process $line; Start-Sleep 4"
    }

    # An administrator works freely.
    Check 'the console is back at the administrator' { $null -ne (Move-ToConsole $admin) }
    Start-Sleep 12
    Check "nothing is set for the administrator ($(Get-Set $adminSid))" { (Get-Set $adminSid) -eq 0 }

    # Without the policy, with the same session.
    $null = Move-ToConsole $id
    Check 'policy without restrictions' { Put-Policy 2 '{}' }
    $t = Wait-For { (Get-Set $sid) -eq 0 -and (& $consent) -eq $consentBefore } 30
    Check "every value is as before ($t s; $(Get-Set $sid) are set)" { $null -ne $t }
    $null = Save-Session '7-after' "Get-Process SystemSettings, explorer -ErrorAction SilentlyContinue | Where-Object MainWindowTitle | Stop-Process -Force; Start-Sleep 3; Start-Process ms-settings:network; Start-Sleep 7"

    # Linor goes away while the student is logged off.
    $null = Put-Policy 3 $all
    $null = Wait-For { (Get-Set $sid) -eq $places.Count } 30
    $null = Move-ToConsole $admin
    $null = Run "$env:SystemRoot\System32\logoff.exe" @("$id")
    $t = Wait-For { -not (Test-Path "Registry::HKEY_USERS\$sid") } 60
    Write-Host "      the registry of the student is closed after $t s"
    Run $setup @('uninstall') | Write-Host
    $code = $LASTEXITCODE
    Check "removal (exit code $code)" { $code -eq 0 }
    $null = Run 'reg.exe' @('load', 'HKU\TrialStudent', 'C:\Users\Student\NTUSER.DAT')
    Check 'removal gives a student who is logged off the values back' {
        (Test-Path 'Registry::HKEY_USERS\TrialStudent\SOFTWARE') -and (Get-Set 'TrialStudent') -eq 0 -and (& $consent) -eq $consentBefore
    }
} catch { $script:failed++; Write-Host "FAIL  script stopped: $($_ | Out-String)" } }

if (Test-Path "$data\logs") {
    Copy-Item "$data\logs" (Join-Path $out 'logs') -Recurse -ErrorAction SilentlyContinue
}
Write-Host "failed checks: $script:failed"
exit $script:failed
