# Do the AppLocker rules of Linor work at once, and go away at once (Stage 5.6, B-1)? It runs the
# code of the agent as SYSTEM, on a disposable Windows machine of GitHub Actions. It changes the
# system, so it refuses to run anywhere else.
#
# Why it is needed: see `SET_RULES` in crates/linor-win/src/applocker.rs. A stop of the service
# stands for a restart of the computer.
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
$bad = 0
# The last word: does an ordinary user start the program with these rules?
$steps = @('enforce', $false), @('enforce', $false), @('enforce --dev-mode', $true), @('enforce', $false), @('off', $true),
    @('stop', $true), @('enforce', $false), @('stop', $true), @('audit', $true),
    @('stop', $true), @('enforce', $false), @('stop', $true), @('enforce', $false), @('stop', $true), @('off', $true)
foreach ($step in $steps) {
    if ($step[0] -eq 'stop') {
        $said = (sc.exe stop AppIDSvc) -join ' '
        foreach ($i in 1..100) { if ((Get-State) -eq 'Stopped') { break }; Start-Sleep -Milliseconds 200 }
        Write-Host "  AppIDSvc $(Get-State)$(if ((Get-State) -ne 'Stopped') { ": $said" })"
        continue
    }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    Set-Rules $step[0]
    $took = [Math]::Round($watch.Elapsed.TotalSeconds, 1)
    $t = Wait-Runs $step[1] 25
    if ($t -eq 'never') { $bad++; Show-State $step[0] }
    Write-Host "RESULT $($step[0]): the program $(if ($step[1]) { 'runs' } else { 'is stopped' }) after $t s (setting took $took s)"
}
Show-State 'after'
Write-Host "RESULT on $($os.EditionID) $($os.CurrentBuildNumber): $bad failed"
exit $bad
