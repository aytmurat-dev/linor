# Looks for what AppLocker needs to work from the first time (Stage 5.6, B-1), on a disposable
# Windows machine of GitHub Actions. It changes the system, so it refuses to run anywhere else.
#   fixture    the rules of the tests, with a folder `C:\Dars & amaliyot\`
#   plain      the same rules without that folder
#   gpupdate   plain, then the group policy is read again
#   converter  plain, then the task of Windows that prepares the rules is started
param([Parameter(Mandatory)][ValidateSet('fixture', 'plain', 'gpupdate', 'converter')][string]$Try)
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
$text = [IO.File]::ReadAllText("$rules\enforce.xml")
if ($Try -ne 'fixture') {
    $text = [regex]::Replace($text, '(?s)\s*<FilePathRule Id="[^"]*" Name="C:\\Dars.*?</FilePathRule>', '')
}
[IO.File]::WriteAllText("$env:TEMP\rules.xml", $text)
Show-State 'before'
sc.exe start AppIDSvc | Out-Null
foreach ($i in 1..50) { if ((Get-State) -eq 'Running') { break }; Start-Sleep -Milliseconds 200 }
Write-Host "without rules the program runs: $(Test-Runs)"
Set-AppLockerPolicy -XmlPolicy "$env:TEMP\rules.xml"
if ($Try -eq 'gpupdate') { gpupdate.exe /target:computer /force | Out-Host }
if ($Try -eq 'converter') { Start-ScheduledTask -TaskPath '\Microsoft\Windows\AppID\' -TaskName 'PolicyConverter' }
$t = Wait-Runs $false 30
Write-Host "RESULT $Try on $($os.EditionID) $($os.CurrentBuildNumber): blocked after $t s"
Show-State 'after'
exit 0
