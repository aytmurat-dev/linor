# Builds a small MSI with nothing but one registry value, for windows-smoke.ps1.
# It only writes the file; nothing is installed here.
param([Parameter(Mandatory)][string]$Out)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$product = '{' + [Guid]::NewGuid().ToString().ToUpper() + '}'
$component = '{' + [Guid]::NewGuid().ToString().ToUpper() + '}'
$installer = New-Object -ComObject WindowsInstaller.Installer
function Invoke-Com {
    param($Object, [string]$Name, [Reflection.BindingFlags]$Kind, [object[]]$Arguments)
    return $Object.GetType().InvokeMember($Name, $Kind, $null, $Object, $Arguments)
}
# 3: a new file.
$db = Invoke-Com $installer 'OpenDatabase' 'InvokeMethod' @($Out, 3)
$sql = @(
    'CREATE TABLE `Property` (`Property` CHAR(72) NOT NULL, `Value` LONGCHAR NOT NULL LOCALIZABLE PRIMARY KEY `Property`)'
    'CREATE TABLE `Directory` (`Directory` CHAR(72) NOT NULL, `Directory_Parent` CHAR(72), `DefaultDir` CHAR(255) NOT NULL LOCALIZABLE PRIMARY KEY `Directory`)'
    'CREATE TABLE `Component` (`Component` CHAR(72) NOT NULL, `ComponentId` CHAR(38), `Directory_` CHAR(72) NOT NULL, `Attributes` SHORT NOT NULL, `Condition` CHAR(255), `KeyPath` CHAR(72) PRIMARY KEY `Component`)'
    'CREATE TABLE `Feature` (`Feature` CHAR(38) NOT NULL, `Feature_Parent` CHAR(38), `Title` CHAR(64) LOCALIZABLE, `Description` CHAR(255) LOCALIZABLE, `Display` SHORT, `Level` SHORT NOT NULL, `Directory_` CHAR(72), `Attributes` SHORT NOT NULL PRIMARY KEY `Feature`)'
    'CREATE TABLE `FeatureComponents` (`Feature_` CHAR(38) NOT NULL, `Component_` CHAR(72) NOT NULL PRIMARY KEY `Feature_`, `Component_`)'
    'CREATE TABLE `Registry` (`Registry` CHAR(72) NOT NULL, `Root` SHORT NOT NULL, `Key` CHAR(255) NOT NULL LOCALIZABLE, `Name` CHAR(255) LOCALIZABLE, `Value` LONGCHAR LOCALIZABLE, `Component_` CHAR(72) NOT NULL PRIMARY KEY `Registry`)'
    'CREATE TABLE `Media` (`DiskId` SHORT NOT NULL, `LastSequence` SHORT NOT NULL, `DiskPrompt` CHAR(64) LOCALIZABLE, `Cabinet` CHAR(255), `VolumeLabel` CHAR(32), `Source` CHAR(72) PRIMARY KEY `DiskId`)'
    'CREATE TABLE `InstallExecuteSequence` (`Action` CHAR(72) NOT NULL, `Condition` CHAR(255), `Sequence` SHORT PRIMARY KEY `Action`)'
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('ProductCode', '$product')"
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('ProductName', 'Trial Program')"
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('ProductVersion', '1.2.3')"
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('ProductLanguage', '1033')"
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('Manufacturer', 'Trial')"
    "INSERT INTO ``Property`` (``Property``, ``Value``) VALUES ('ALLUSERS', '1')"
    "INSERT INTO ``Directory`` (``Directory``, ``DefaultDir``) VALUES ('TARGETDIR', 'SourceDir')"
    # 260: a value of the 64-bit registry is the key path.
    "INSERT INTO ``Component`` (``Component``, ``ComponentId``, ``Directory_``, ``Attributes``, ``KeyPath``) VALUES ('Main', '$component', 'TARGETDIR', 260, 'Main')"
    "INSERT INTO ``Feature`` (``Feature``, ``Level``, ``Attributes``) VALUES ('Main', 1, 0)"
    "INSERT INTO ``FeatureComponents`` (``Feature_``, ``Component_``) VALUES ('Main', 'Main')"
    "INSERT INTO ``Registry`` (``Registry``, ``Root``, ``Key``, ``Name``, ``Value``, ``Component_``) VALUES ('Main', 2, 'SOFTWARE\TrialProgram', 'Installed', 'yes', 'Main')"
    "INSERT INTO ``Media`` (``DiskId``, ``LastSequence``) VALUES (1, 0)"
)
$actions = @(
    @('CostInitialize', 800), @('FileCost', 900), @('CostFinalize', 1000), @('InstallValidate', 1400),
    @('InstallInitialize', 1500), @('ProcessComponents', 1600), @('UnpublishFeatures', 1800),
    @('RemoveRegistryValues', 2600), @('WriteRegistryValues', 5000), @('RegisterUser', 6000),
    @('RegisterProduct', 6100), @('PublishFeatures', 6300), @('PublishProduct', 6400), @('InstallFinalize', 6600)
)
$sql += $actions | ForEach-Object { "INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Sequence``) VALUES ('$($_[0])', $($_[1]))" }
foreach ($line in $sql) {
    $view = Invoke-Com $db 'OpenView' 'InvokeMethod' @($line)
    $null = Invoke-Com $view 'Execute' 'InvokeMethod' @()
    $null = Invoke-Com $view 'Close' 'InvokeMethod' @()
}
$info = Invoke-Com $db 'SummaryInformation' 'GetProperty' @(9)
# Title, author, template, package code, version of Windows Installer, kind of the source.
$values = @{ 2 = 'Installation Database'; 4 = 'Trial'; 7 = 'x64;1033'; 9 = '{' + [Guid]::NewGuid().ToString().ToUpper() + '}'; 14 = 500; 15 = 2 }
foreach ($id in $values.Keys) { $null = Invoke-Com $info 'Property' 'SetProperty' @($id, $values[$id]) }
$null = Invoke-Com $info 'Persist' 'InvokeMethod' @()
$null = Invoke-Com $db 'Commit' 'InvokeMethod' @()
foreach ($object in $info, $db, $installer) { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($object) }
[GC]::Collect(); [GC]::WaitForPendingFinalizers()
