# Finds out what AppLocker needs to follow new rules at once (Stage 5.6, B-1), on a disposable
# Windows machine of GitHub Actions. It changes the system, so it refuses to run anywhere else.
#   nothing    the service runs, and the rules are set
#   waited     the same, but the service has been running for a minute
#   converter  after every change SYSTEM starts the program of Windows that prepares the rules
param([Parameter(Mandatory)][ValidateSet('nothing', 'waited', 'converter')][string]$Try)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for a disposable GitHub Actions machine.' }
$rules = Join-Path (Split-Path -Parent $PSScriptRoot) 'crates\linor-core\tests\applocker'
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
sc.exe start AppIDSvc | Out-Null
foreach ($i in 1..50) { if ((Get-State) -eq 'Running') { break }; Start-Sleep -Milliseconds 200 }
if ($Try -eq 'waited') { Start-Sleep 60 }
Write-Host "without rules the program runs: $(Test-Runs)"
# SYSTEM, like the agent of Linor.
$action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\appidpolicyconverter.exe"
$null = Register-ScheduledTask -TaskName TrialConverter -Action $action -User 'S-1-5-18' -Force
$bad = 0
# The last word: does an ordinary user start the program with these rules?
foreach ($step in @('enforce', $false), @('dev_mode', $true), @('enforce', $false), @('off', $true), @('enforce', $false), @('audit', $true)) {
    Set-AppLockerPolicy -XmlPolicy "$rules\$($step[0]).xml"
    if ($Try -eq 'converter') { Start-ScheduledTask -TaskName TrialConverter }
    $t = Wait-Runs $step[1] 25
    if ($t -eq 'never') { $bad++ }
    Write-Host "RESULT $Try, $($step[0]): the program $(if ($step[1]) { 'runs' } else { 'is stopped' }) after $t s"
}
if ($Try -eq 'converter') { Write-Host "  exit code of the converter: $((Get-ScheduledTaskInfo TrialConverter).LastTaskResult)" }
Show-State 'after'
Write-Host "RESULT $Try on $($os.EditionID) $($os.CurrentBuildNumber): $bad of 6 failed"
exit 0
