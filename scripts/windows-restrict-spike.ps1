# Trial of the restrictions for students (Stage 9.3 of docs/PLAN-NEXT.md). Run by a person, as
# administrator, on a separate test computer with Windows 11 Education that is not frozen.
# Never on a computer that somebody works on.
#   powershell -ExecutionPolicy Bypass -File windows-restrict-spike.ps1 -Student <name> -Apply store
#
# The student is an ordinary user and has to be logged on (use "Switch user"), because the values
# go to the registry of that user. The steps for every restriction, one at a time:
#   1. -Apply <name>             sets it
#   2. look at the student's session: does it work at once, or only after a new logon?
#   3. look at the account of the administrator: nothing may change there
#   4. -Answer store_ok=yes,store_relogin=no
#   5. -Undo                     gives every old value back; look again
# At the end: -Report            all values and answers -> report.json. Send that file back.
#
# What it changes:
#   wallpaper   HKU\<student>\...\Policies\ActiveDesktop  NoChangingWallPaper
#               HKU\<student>\...\Policies\Explorer       NoThemesTab
#               HKU\<student>\...\Policies\System         Wallpaper, WallpaperStyle
#   settings    HKU\<student>\...\Policies\Explorer       SettingsPageVisibility
#   cpl         HKU\<student>\...\Policies\Explorer       RestrictCpl (empty list: no page is shown)
#   control     HKU\<student>\...\Policies\Explorer       DisallowRun, with control.exe in its list
#   password    HKU\<student>\...\Policies\System         DisableChangePassword
#   store       HKU\<student>\SOFTWARE\Policies\Microsoft\WindowsStore  RemoveWindowsStore
#   consent     HKLM\...\Policies\System                  ConsentPromptBehaviorUser
# The values from before the first change are in before.json, and -Undo needs that file.
param(
    [Parameter(Mandatory)][string]$Student,
    [ValidateSet('wallpaper', 'settings', 'cpl', 'control', 'password', 'store', 'consent')][string[]]$Apply,
    [string]$Picture = 'C:\Windows\Web\Screen\img100.jpg',
    [string[]]$Answer,
    [switch]$Undo,
    [switch]$Report
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:ProgramData 'LinorSpike'
$beforeFile = Join-Path $dir 'before.json'
$answerFile = Join-Path $dir 'answers.json'
$reportFile = Join-Path $dir 'report.json'

$me = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run it as administrator.' }
$sid = (New-Object Security.Principal.NTAccount($Student)).Translate([Security.Principal.SecurityIdentifier]).Value
if (-not (Test-Path "Registry::HKEY_USERS\$sid")) { throw "$Student is not logged on." }
$admins = Get-LocalGroupMember -SID 'S-1-5-32-544' | ForEach-Object { $_.SID.Value }
if ($admins -contains $sid) { throw "$Student is an administrator; the trial needs an ordinary user." }
New-Item -ItemType Directory -Force $dir | Out-Null

$policies = "Registry::HKEY_USERS\$sid\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies"
$pages = 'display', 'sound', 'sound-devices', 'apps-volume', 'mousetouchpad', 'devices-touchpad', 'typing',
    'regionlanguage', 'easeofaccess-display', 'easeofaccess-visualeffects', 'easeofaccess-mousepointer',
    'easeofaccess-cursor', 'easeofaccess-magnifier', 'easeofaccess-colorfilter', 'easeofaccess-highcontrast',
    'easeofaccess-narrator', 'easeofaccess-audio', 'easeofaccess-closedcaptioning',
    'easeofaccess-speechrecognition', 'easeofaccess-keyboard', 'easeofaccess-mouse', 'easeofaccess-eyecontrol'

function Value { param([string]$For, [string]$Key, [string]$Name, [string]$Type, $Data)
    [pscustomobject]@{ For = $For; Key = $Key; Name = $Name; Type = $Type; Data = $Data }
}
$values = @(
    Value 'wallpaper' "$policies\ActiveDesktop" 'NoChangingWallPaper' 'DWord' 1
    Value 'wallpaper' "$policies\Explorer" 'NoThemesTab' 'DWord' 1
    Value 'wallpaper' "$policies\System" 'Wallpaper' 'String' $Picture
    Value 'wallpaper' "$policies\System" 'WallpaperStyle' 'String' '10'
    Value 'settings' "$policies\Explorer" 'SettingsPageVisibility' 'String' ('showonly:' + ($pages -join ';'))
    Value 'cpl' "$policies\Explorer" 'RestrictCpl' 'DWord' 1
    Value 'control' "$policies\Explorer" 'DisallowRun' 'DWord' 1
    Value 'control' "$policies\Explorer\DisallowRun" '1' 'String' 'control.exe'
    Value 'password' "$policies\System" 'DisableChangePassword' 'DWord' 1
    Value 'store' "Registry::HKEY_USERS\$sid\SOFTWARE\Policies\Microsoft\WindowsStore" 'RemoveWindowsStore' 'DWord' 1
    Value 'consent' 'Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' 'ConsentPromptBehaviorUser' 'DWord' 0
)

function Read-Value { param($Value)
    if (-not (Test-Path $Value.Key)) { return $null }
    $item = Get-ItemProperty -Path $Value.Key
    if ($item.PSObject.Properties.Name -notcontains $Value.Name) { return $null }
    return $item.($Value.Name)
}

function Read-Json { param([string]$File)
    if (Test-Path $File) { return @(Get-Content -Raw -Encoding UTF8 $File | ConvertFrom-Json | ForEach-Object { $_ }) }
    return @()
}

function Write-Json { param([string]$File, $Data)
    # Not through the pipeline: it would turn a list of one into a single object.
    [IO.File]::WriteAllText($File, (ConvertTo-Json -InputObject @($Data) -Depth 4))
}

# The first step, before any change; a second run must not take its own values for the old ones.
if (-not (Test-Path $beforeFile)) {
    if ($Undo) { throw 'Nothing was changed yet.' }
    Write-Json $beforeFile @($values | ForEach-Object {
        $old = Read-Value $_
        [pscustomobject]@{ Key = $_.Key; Name = $_.Name; Type = $_.Type; Was = ($null -ne $old); Data = $old }
    })
}
if (@(Read-Json $beforeFile | Where-Object { $_.Key -like '*HKEY_USERS*' -and $_.Key -notlike "*$sid*" }).Count) {
    throw "$beforeFile belongs to another student: run -Undo for that one first."
}

foreach ($value in $values | Where-Object { $Apply -contains $_.For }) {
    if (-not (Test-Path $value.Key)) { New-Item -Path $value.Key -Force | Out-Null }
    Set-ItemProperty -Path $value.Key -Name $value.Name -Type $value.Type -Value $value.Data
    Write-Host "$($value.For): $($value.Name) = $($value.Data)"
}

if ($Undo) {
    foreach ($old in Read-Json $beforeFile) {
        if ($old.Was) { Set-ItemProperty -Path $old.Key -Name $old.Name -Type $old.Type -Value $old.Data }
        elseif (Test-Path $old.Key) { Remove-ItemProperty -Path $old.Key -Name $old.Name -ErrorAction SilentlyContinue }
    }
    Remove-Item $beforeFile
    Write-Host 'Every value is as it was before.'
}

if ($Answer) {
    $answers = @(Read-Json $answerFile)
    foreach ($text in $Answer -split ',') {
        $name, $said = $text -split '=', 2
        if (-not $said) { throw "$text : write it as name=yes" }
        $answers = @($answers | Where-Object { $_.Name -ne $name }) + [pscustomobject]@{ Name = $name; Said = $said }
    }
    Write-Json $answerFile $answers
}

if ($Report) {
    $windows = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
    Write-Json $reportFile ([pscustomobject]@{
        Windows = "$($windows.EditionID) $($windows.CurrentBuildNumber).$($windows.UBR)"
        Values = @($values | ForEach-Object { [pscustomobject]@{ For = $_.For; Name = $_.Name; Now = (Read-Value $_) } })
        Answers = @(Read-Json $answerFile)
    })
    Write-Host $reportFile
}
