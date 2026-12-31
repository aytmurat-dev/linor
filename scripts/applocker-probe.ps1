# Do the AppLocker rules of Linor work at once, and go away at once (Stage 5.6, B-1)? It runs the
# code of the agent as SYSTEM, on a disposable Windows machine of GitHub Actions. It changes the
# system, so it refuses to run anywhere else.
#
# Why it is needed: for about two minutes after its start the service of Windows does not notice
# new rules, and it never does later. Without the help of Linor they stopped nothing.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for a disposable GitHub Actions machine.' }
$shared = 'C:\LinorData'
$log = 'Microsoft-Windows-AppLocker/EXE and DLL'
New-Item -ItemType Directory -Force $shared | Out-Null

$secure = ConvertTo-SecureString ([Guid]::NewGuid().ToString('N') + 'aA1!') -AsPlainText -Force
New-LocalUser 'Measure' -Password $secure -PasswordNeverExpires | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'Measure' -ErrorAction SilentlyContinue
$user = New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\Measure", $secure)
Copy-Item "$env:SystemRoot\System32\whoami.exe" "$shared\trial.exe"
icacls.exe $shared /grant '*S-1-5-32-545:(OI)(CI)RX' | Out-Null

function Get-State { (Get-Service AppIDSvc).Status }
function Test-Runs {
    try {
        $p = Start-Process "$shared\trial.exe" -Credential $user -WorkingDirectory 'C:\Users\Public' -PassThru -WindowStyle Hidden
        [void]$p.WaitForExit(10000)
        return $true
    } catch { return $false }
}
# Seconds until the program runs or does not, or "never".
function Wait-Runs {
    param([bool]$Want, [int]$Seconds)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if ((Test-Runs) -eq $Want) { return [Math]::Round($watch.Elapsed.TotalSeconds, 1) }
        Start-Sleep -Milliseconds 300
    }
    return 'never'
}
$os = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Write-Host "Windows: $($os.ProductName) $($os.EditionID) $($os.CurrentBuildNumber).$($os.UBR); AppIDSvc at the beginning: $(Get-State)"
function Show-State {
    param([string]$When)
    Write-Host "STATE $When"
    Write-Host "  now $((Get-Date).ToString('HH:mm:ss')), AppIDSvc $(Get-State), gpsvc $((Get-Service gpsvc).Status)"
    $key = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\SrpV2'
    foreach ($k in Get-ChildItem $key -ErrorAction SilentlyContinue) {
        Write-Host "  registry $($k.PSChildName): mode $($k.GetValue('EnforcementMode')), rules $($k.SubKeyCount)"
    }
    Get-ChildItem "$env:SystemRoot\System32\AppLocker" -Recurse -File -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host "  file $($_.LastWriteTime.ToString('HH:mm:ss')) $($_.Length) $($_.Name)" }
    foreach ($t in Get-ScheduledTask -TaskPath '\Microsoft\Windows\AppID\') {
        $i = $t | Get-ScheduledTaskInfo
        Write-Host "  task $($t.TaskName): $($t.State), last $($i.LastRunTime.ToString('HH:mm:ss')) result $($i.LastTaskResult)"
    }
    foreach ($name in $log, 'Microsoft-Windows-AppID/Operational') {
        Get-WinEvent -FilterHashtable @{ LogName = $name; StartTime = $from } -MaxEvents 5 -ErrorAction SilentlyContinue |
            ForEach-Object { Write-Host "  event $($_.TimeCreated.ToString('HH:mm:ss')) $($_.Id) $(($_.Message -split "`n")[0])" }
    }
}
$from = Get-Date
Show-State 'before'
(Get-ScheduledTask -TaskPath '\Microsoft\Windows\AppID\' -TaskName PolicyConverter | Export-ScheduledTask) -split "`n" |
    Where-Object { $_ -match 'Command|Arguments|UserId|StateName|Trigger' } | ForEach-Object { Write-Host "  $($_.Trim())" }
$xtask = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\xtask.exe'
# SYSTEM, like the agent of Linor. Returns the exit code.
function Set-Rules {
    param([string]$Arguments)
    $action = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c set GITHUB_ACTIONS=true&& `"$xtask`" dev applocker --set --mode $Arguments > `"$env:ProgramData\trial.txt`" 2>&1"
    $null = Register-ScheduledTask -TaskName TrialRules -Action $action -User 'S-1-5-18' -Force
    Start-ScheduledTask -TaskName TrialRules
    do { Start-Sleep -Milliseconds 100 } while ((Get-ScheduledTask TrialRules).State -ne 'Ready')
    $code = (Get-ScheduledTaskInfo TrialRules).LastTaskResult
    if ($code) { Write-Host "  exit code ${code}: $(Get-Content -Raw "$env:ProgramData\trial.txt")" }
}
Write-Host "without rules the program runs: $(Test-Runs)"
function Stop-Rules { sc.exe stop AppIDSvc | Out-Null; foreach ($i in 1..100) { if ((Get-State) -eq 'Stopped') { return }; Start-Sleep -Milliseconds 200 } }
function Show-Gp {
    $k = Get-Item 'HKLM:\SYSTEM\CurrentControlSet\Control\Srp\GP' -ErrorAction SilentlyContinue
    if ($k) { foreach ($n in $k.GetValueNames()) { Write-Host "  gp $n = $($k.GetValue($n))" }; Write-Host "  gp keys: $($k.GetSubKeyNames() -join ' ')" }
    $f = Get-Item "$env:SystemRoot\System32\AppLocker\Exe.AppLocker" -ErrorAction SilentlyContinue
    if ($f) { Write-Host "  Exe.AppLocker $($f.LastWriteTime.ToString('HH:mm:ss.f')) $($f.Length); now $((Get-Date).ToString('HH:mm:ss.f'))" }
}
function Convert-Rules {
    $action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\appidpolicyconverter.exe"
    $null = Register-ScheduledTask -TaskName TrialConverter -Action $action -User 'S-1-5-18' -Force
    Start-ScheduledTask TrialConverter
    do { Start-Sleep -Milliseconds 100; $c = (Get-ScheduledTaskInfo TrialConverter).LastTaskResult } while ($c -eq 267011 -or $c -eq 267009)
    Write-Host "  converter: $c"
}
$fixes = [ordered]@{
    'the converter again at once' = { Convert-Rules }
    'the converter again after 10 s' = { Start-Sleep 10; Convert-Rules }
    'without the old files' = { Remove-Item "$env:SystemRoot\System32\AppLocker\*.AppLocker"; Convert-Rules }
    'the rules and the converter again' = { Set-Rules 'enforce' }
    'other rules, then these again' = { Set-Rules 'enforce --dev-mode'; Set-Rules 'enforce' }
}
foreach ($name in $fixes.Keys) {
    Set-Rules 'enforce'; Set-Rules 'off'
    Stop-Rules
    Set-Rules 'enforce'
    Write-Host "RESULT before: stopped after $(Wait-Runs $false 4) s"
    Show-Gp
    & $fixes[$name]
    Write-Host "RESULT ${name}: stopped after $(Wait-Runs $false 5) s"
    Show-Gp
}
exit 0
