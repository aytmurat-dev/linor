# UWF test of Stage 0.6. Run by a person, as administrator, in a virtual machine with a snapshot:
#   powershell -ExecutionPolicy Bypass -File C:\LinorSpike\uwf-spike.ps1 <step>
# Copy the script to C:\LinorSpike first. The steps in order; "restart" restarts the computer:
#   feature    turn the Windows feature on                                   restart
#   setup      folders, overlay, exclusions, filter on                       restart
#   read       state from CIM -> uwf-cim.json; repeat it whenever you like
#   files      one file on the desktop and in both excluded folders          restart
#   check      which of the three files are left (the desktop file must be gone)
#   overlay    2 GB file on the desktop, consumption, events of uwfvol       restart (empties it)
#   boots      one counted restart; repeat it until it says "finished" (20)    restart
#   thaw       filter off                                                    restart
#   key        in the thawed session: empty key, filter on                   restart
#   commit     in the frozen session: stores a registry value                restart
#   committed  shows the value, then deletes it from the disk                restart
#   deleted    the value must not exist any more
#   servicing  servicing mode; watch the screen until the computer is back   restart
#   keys       exclusions of Defender, of the domain password and of the time zone, thawed
#   defender   frozen, after two restarts and an update of Defender: the service must run
#   domain     frozen, only in a domain, a month later: the trust must still hold
#   fix1       only if `boots` met a failure, thawed: bootstatuspolicy
#   fix2       only if fix1 does not help, thawed: exclusion of bootstat.dat
# Everything is written to C:\LinorSpike\uwf.log. Send that directory back.
param([Parameter(Mandatory)][ValidateSet('feature', 'setup', 'read', 'files', 'check', 'overlay', 'boots',
    'thaw', 'key', 'commit', 'committed', 'deleted', 'servicing', 'keys', 'defender', 'domain', 'fix1', 'fix2')][string]$Step)
$ErrorActionPreference = 'Stop'
$dir = 'C:\LinorSpike'
$log = "$dir\uwf.log"
$data = 'C:\ProgramData\Linor\Student'
$shared = 'C:\LinorData'
$au = 'HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
$counter = "$shared\boots.txt"
$desktop = [Environment]::GetFolderPath('Desktop')

New-Item -ItemType Directory -Force $dir | Out-Null

function Write-Log { param([string]$Text)
    $line = "$(Get-Date -Format s)  $Text"
    Write-Host $line
    Add-Content -LiteralPath $log -Value $line -Encoding UTF8
}

function Run { param([string]$Exe, [string[]]$Arguments)
    Write-Log "> $Exe $($Arguments -join ' ')"
    # Windows PowerShell turns redirected error lines into errors.
    $ErrorActionPreference = 'Continue'
    $out = (& $Exe @Arguments 2>&1 | Out-String) -replace "`0", ''
    $code = $LASTEXITCODE
    Write-Log "exit code $code`n$($out.Trim())"
}

function Restart { Write-Log 'restart'; & shutdown.exe /r /t 5 }

function Read-State {
    $state = [ordered]@{}
    foreach ($class in 'UWF_Filter', 'UWF_Volume', 'UWF_Overlay', 'UWF_OverlayConfig', 'UWF_Servicing') {
        $state[$class] = @(Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName $class |
            Select-Object * -ExcludeProperty Cim*, PSComputerName)
    }
    $json = $state | ConvertTo-Json -Depth 4
    Set-Content -LiteralPath "$dir\uwf-cim.json" -Value $json -Encoding UTF8
    Write-Log $json
}

Write-Log "==== $Step"
switch ($Step) {
    'feature' {
        Run 'dism.exe' @('/online', '/Enable-Feature', '/FeatureName:Client-UnifiedWriteFilter', '/NoRestart')
        Restart
    }
    'setup' {
        New-Item -ItemType Directory -Force $data, $shared | Out-Null
        Run 'uwfmgr.exe' @('overlay', 'set-type', 'Disk')
        Run 'uwfmgr.exe' @('overlay', 'set-size', '8192')
        Run 'uwfmgr.exe' @('volume', 'protect', 'C:')
        # The directory of this test is excluded as well, otherwise its log is lost.
        foreach ($path in $data, $shared, $dir) { Run 'uwfmgr.exe' @('file', 'add-exclusion', $path) }
        # Linor has to know how a repeated exclusion and the list look.
        Run 'uwfmgr.exe' @('file', 'add-exclusion', $shared)
        Run 'uwfmgr.exe' @('file', 'get-exclusions', 'C:')
        Run 'uwfmgr.exe' @('filter', 'enable')
        Restart
    }
    'read' { Read-State; Run 'uwfmgr.exe' @('get-config') }
    'files' {
        foreach ($path in $desktop, $shared, $data) { Set-Content -LiteralPath "$path\linor-test.txt" -Value 'x' }
        Restart
    }
    'check' {
        foreach ($path in $desktop, $shared, $data) { Write-Log "$path : $(Test-Path "$path\linor-test.txt")" }
    }
    'overlay' {
        Read-State
        $file = [IO.File]::Create("$desktop\linor-big.bin")
        try {
            $block = New-Object byte[] (16MB)
            (New-Object Random).NextBytes($block)
            1..128 | ForEach-Object { $file.Write($block, 0, $block.Length) }
        } finally { $file.Dispose() }
        Read-State
        $events = foreach ($name in (Get-WinEvent -ListLog * -ErrorAction SilentlyContinue).LogName) {
            Get-WinEvent -FilterHashtable @{ LogName = $name; ProviderName = 'uwfvol' } -MaxEvents 20 -ErrorAction SilentlyContinue
        }
        Write-Log ($events | Select-Object LogName, Id, TimeCreated, Message | Format-List | Out-String)
        Restart
    }
    'boots' {
        $count = if (Test-Path $counter) { [int](Get-Content $counter) } else { 0 }
        $count++
        Set-Content -LiteralPath $counter -Value $count
        Write-Log "start $count of 20"
        if ($count -lt 20) { Restart } else {
            Remove-Item $counter
            Write-Log 'finished. Write down how often "Automatic Repair" was seen.'
        }
    }
    'thaw' { Run 'uwfmgr.exe' @('filter', 'disable'); Restart }
    'key' {
        Run 'reg.exe' @('add', $au, '/f')
        Run 'uwfmgr.exe' @('filter', 'enable')
        Restart
    }
    'commit' {
        Run 'reg.exe' @('add', $au, '/v', 'NoAutoUpdate', '/t', 'REG_DWORD', '/d', '1', '/f')
        Run 'uwfmgr.exe' @('registry', 'commit', $au, 'NoAutoUpdate')
        Restart
    }
    'committed' {
        Run 'reg.exe' @('query', $au, '/v', 'NoAutoUpdate')
        Run 'uwfmgr.exe' @('registry', 'commit-delete', $au, 'NoAutoUpdate')
        Restart
    }
    'deleted' { Run 'reg.exe' @('query', $au, '/v', 'NoAutoUpdate') }
    'servicing' { Run 'uwfmgr.exe' @('servicing', 'enable'); Restart }
    'keys' {
        # The same list as FROZEN_KEYS in crates/linor-core/src/consts.rs.
        $keys = 'SOFTWARE\Microsoft\Windows Defender', 'SECURITY\Policy\Secrets\$MACHINE.ACC',
            'SYSTEM\CurrentControlSet\Control\TimeZoneInformation'
        $keys += 'WdBoot', 'WdFilter', 'WdNisDrv', 'WdNisSvc', 'WinDefend' |
            ForEach-Object { "SYSTEM\CurrentControlSet\Services\$_" }
        foreach ($key in $keys) { Run 'uwfmgr.exe' @('registry', 'add-exclusion', "HKLM\$key") }
        Run 'uwfmgr.exe' @('registry', 'get-exclusions')
    }
    'defender' {
        Write-Log (Get-Service WinDefend, WdNisSvc | Select-Object Name, Status | Out-String)
        Write-Log (Get-MpComputerStatus | Select-Object AMServiceEnabled, AMProductVersion, AntivirusSignatureLastUpdated | Out-String)
    }
    'domain' { Write-Log "secure channel: $(Test-ComputerSecureChannel)" }
    'fix1' { Run 'bcdedit.exe' @('/set', '{default}', 'bootstatuspolicy', 'ignoreallfailures') }
    'fix2' { Run 'uwfmgr.exe' @('file', 'add-exclusion', 'C:\Windows\bootstat.dat') }
}
