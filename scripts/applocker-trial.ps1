# Looks for the order of steps in which AppLocker works from the first time (Stage 5.6, B-1), on a
# disposable Windows machine of GitHub Actions. It changes the system, so it refuses to run
# anywhere else.
#   linor    the rules are set while the service is stopped, then the service is started
#   ready    the service runs before the rules are set
#   pending  the rules are set while the service is starting
param([Parameter(Mandatory)][ValidateSet('linor', 'ready', 'pending')][string]$Order, [int]$Rounds = 3)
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
function Set-Rules { param([string]$Mode) Set-AppLockerPolicy -XmlPolicy "$rules\$Mode.xml" }
function Start-Rules { sc.exe start AppIDSvc | Out-Null; $LASTEXITCODE }
function Wait-State {
    param([string]$Want)
    foreach ($i in 1..100) { if ((Get-State) -eq $Want) { return }; Start-Sleep -Milliseconds 200 }
    Write-Host "      the service is $(Get-State) and not $Want"
}

$os = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Write-Host "Windows: $($os.ProductName) $($os.EditionID) $($os.CurrentBuildNumber).$($os.UBR); AppIDSvc at the beginning: $(Get-State)"
# Loads the module, so that the next call takes no time.
$null = Get-AppLockerPolicy -Local -Xml
Write-Host "without rules the program runs: $(Test-Runs)"
$bad = 0
foreach ($round in 1..$Rounds) {
    if ($Order -ne 'ready') {
        sc.exe stop AppIDSvc | Out-Null
        Wait-State 'Stopped'
    }
    $from = Get-Date
    switch ($Order) {
        'linor' { Set-Rules 'enforce'; $state = Get-State; $code = Start-Rules }
        'ready' { $code = Start-Rules; Wait-State 'Running'; $state = Get-State; Set-Rules 'enforce' }
        'pending' { $code = Start-Rules; $state = Get-State; Set-Rules 'enforce' }
    }
    $t = Wait-Runs $false 40
    Write-Host "RESULT $Order round ${round}: blocked after $t s (service at the time of the rules: $state, start code $code, now $(Get-State))"
    Get-WinEvent -FilterHashtable @{ LogName = $log; StartTime = $from } -ErrorAction SilentlyContinue | Sort-Object TimeCreated |
        Select-Object -First 8 | ForEach-Object { Write-Host "      $($_.TimeCreated.ToString('HH:mm:ss.f')) $($_.Id) $(($_.Message -split "`n")[0])" }
    if ($t -eq 'never') {
        $bad++
        Get-ChildItem "$env:SystemRoot\System32\AppLocker" -Recurse -File -ErrorAction SilentlyContinue |
            ForEach-Object { Write-Host "      $($_.LastWriteTime.ToString('HH:mm:ss')) $($_.Length) $($_.FullName)" }
        Set-Rules 'enforce'
        Write-Host "RESULT $Order round ${round}: the same rules again: blocked after $(Wait-Runs $false 15) s"
        sc.exe stop AppIDSvc | Out-Null; Wait-State 'Stopped'; $null = Start-Rules
        Write-Host "RESULT $Order round ${round}: the service started again: blocked after $(Wait-Runs $false 15) s"
    }
    Set-Rules 'off'
    Write-Host "RESULT $Order round ${round}: without rules it runs after $(Wait-Runs $true 40) s"
}
Write-Host "RESULT $Order on $($os.EditionID) $($os.CurrentBuildNumber): $bad of $Rounds failed"
exit 0
