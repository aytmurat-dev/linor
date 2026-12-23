# Measures AppLocker on a disposable Windows machine of GitHub Actions: `applocker_ok` and
# `applocker_apply_delay_s` (Stage 5.6, point 1). It changes the system, so it refuses to run
# anywhere else. A classroom computer may be slower.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for a disposable GitHub Actions machine.' }
$root = Split-Path -Parent $PSScriptRoot
$xtask = Join-Path $root 'target\debug\xtask.exe'
$work = Join-Path $env:RUNNER_TEMP 'linor-measure'
$shared = 'C:\LinorData'
New-Item -ItemType Directory -Force $work, $shared | Out-Null

# The service has to start for SYSTEM.
$out = "$env:ProgramData\linor-appid.txt"
schtasks.exe /Create /TN LinorMeasure /SC ONCE /ST 00:00 /RU SYSTEM /F /TR "cmd.exe /c sc.exe start AppIDSvc > $out 2>&1 & sc.exe query AppIDSvc >> $out" | Out-Null
schtasks.exe /Run /TN LinorMeasure | Out-Null
Start-Sleep 8
Write-Host "MEASURE AppIDSvc started by SYSTEM:`n$(Get-Content -Raw $out)"
schtasks.exe /Delete /TN LinorMeasure /F | Out-Null

$password = [Guid]::NewGuid().ToString('N') + 'aA1!'
$secure = ConvertTo-SecureString $password -AsPlainText -Force
New-LocalUser 'Measure' -Password $secure -PasswordNeverExpires | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'Measure' -ErrorAction SilentlyContinue
$user = New-Object Management.Automation.PSCredential("$env:COMPUTERNAME\Measure", $secure)
Copy-Item "$env:SystemRoot\System32\whoami.exe" "$shared\trial.exe"
icacls.exe $shared /grant '*S-1-5-32-545:(OI)(CI)RX' | Out-Null

function Test-Runs {
    param([string]$Exe)
    try {
        $p = Start-Process $Exe -Credential $user -WorkingDirectory 'C:\Users\Public' -PassThru -WindowStyle Hidden
        [void]$p.WaitForExit(10000)
        return $true
    } catch { $script:reason = $_.Exception.Message; return $false }
}
# Seconds until the program runs or does not, or nothing.
function Wait-Runs {
    param([bool]$Want)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt 90) {
        if ((Test-Runs "$shared\trial.exe") -eq $Want) { return [Math]::Round($watch.Elapsed.TotalSeconds, 1) }
        Start-Sleep -Milliseconds 500
    }
}
function Set-Mode {
    param([string[]]$Arguments)
    $xml = (& $xtask dev applocker @Arguments) -join "`n"
    [IO.File]::WriteAllText("$work\policy.xml", $xml)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    Set-AppLockerPolicy -XmlPolicy "$work\policy.xml"
    Write-Host "MEASURE Set-AppLockerPolicy ($Arguments): $([Math]::Round($watch.Elapsed.TotalSeconds, 1)) s"
}

$script:reason = ''
Write-Host "MEASURE without rules the program runs: $(Test-Runs "$shared\trial.exe") $script:reason"
try {
    foreach ($round in 1, 2) {
        Set-Mode '--mode', 'enforce'
        Write-Host "MEASURE round ${round}: blocked after $(Wait-Runs $false) s; $script:reason"
        Write-Host "MEASURE a program of Windows runs: $(Test-Runs "$env:SystemRoot\System32\whoami.exe")"
        Set-Mode '--mode', 'enforce', '--dev-mode'
        Write-Host "MEASURE round ${round}: allowed after $(Wait-Runs $true) s"
    }
    Set-Mode '--mode', 'audit'
    Write-Host "MEASURE audit: runs after $(Wait-Runs $true) s"
    Start-Sleep 3
} finally {
    Set-Mode '--mode', 'off'
}
Write-Host "MEASURE off: runs after $(Wait-Runs $true) s"
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-AppLocker/EXE and DLL'; Id = 8003, 8004 } -MaxEvents 4 -ErrorAction SilentlyContinue |
    ForEach-Object { Write-Host "MEASURE event $($_.Id):`n$($_.ToXml())" }
exit 0
