# SPDX-License-Identifier: GPL-2.0-or-later
# Installs, updates and uninstalls with a built Windows installer and with the
# published 0.7.0 one, and compares what each leaves behind: the registry, the
# files and the shortcuts. Only the version, the size and the files' contents
# may differ.
#
#   pwsh scripts/test-windows-installer.ps1 -Installer <exe> -Version <its version>
#
# It installs and deletes Pipette for the current user and writes under HKLM:
# it runs on a throwaway CI runner only. The output is one "ok" line for each
# check; a state that differs is printed line by line, and the script stops.
#
# A stand-in takes the program's place where it is started or has to be
# running: it writes down the command line it was started with and needs no
# window.

param(
  [Parameter(Mandatory)][string] $Installer,
  [Parameter(Mandatory)][string] $Version
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

if (-not $env:CI) { throw 'test-windows-installer.ps1 installs and uninstalls Pipette for the current user: it runs in CI only.' }
if (-not $IsWindows) { throw 'test-windows-installer.ps1 runs on Windows.' }

$repo = Split-Path $PSScriptRoot -Parent
$Installer = (Resolve-Path -LiteralPath $Installer).Path
# Not the temporary folder, whose path may be in short names: programs may name
# their own path in long ones.
$work = Join-Path $env:RUNNER_TEMP 'pipette-installer-test'
New-Item -ItemType Directory -Force -Path $work | Out-Null

$oldVersion = '0.7.0'
$oldHash = '9A339FF2A5C9082EA36FD8B9941AFFAFC3485151A37BE2CD77F6B46379D9EA82'
$old = Join-Path $work "Pipette-$oldVersion-win-x64.exe"

$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$uninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Pipette'
$v04Key = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\ea2785fe-f9f8-5f54-9882-47312c59a4b9'
$publisherKey = 'Software\darakuneko'
$runKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$ifeo = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\pipette.exe'

$installDir = Join-Path $env:LOCALAPPDATA 'Pipette'
$chosenDir = Join-Path $work 'Chosen Folder\Pipette'
$v04Dir = Join-Path $work 'Pipette 0.4'
$shortcutFolders = @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('DesktopDirectory'))

# The program's data, and the folders the uninstaller's check box deletes.
$dataFolders = @(
  (Join-Path $env:APPDATA 'pipette-desktop'),
  (Join-Path $env:APPDATA 'app.pipette.desktop'),
  (Join-Path $env:LOCALAPPDATA 'app.pipette.desktop')
)

function Assert-That([bool] $Condition, [string] $What) {
  if (-not $Condition) { throw "failed: $What" }
  Write-Host "ok   $What"
}

# --- Running setup programs ---------------------------------------------------

# Waits for the process itself, not for what it started.
function Invoke-Setup([string] $What, [string] $Program, [string] $Arguments, [int] $ExitCode = 0) {
  Write-Host "run  ${What}: $(Split-Path $Program -Leaf) $Arguments"
  $process = Start-Process -FilePath $Program -ArgumentList $Arguments -PassThru
  $null = $process.Handle # Without it ExitCode is not kept.
  if (-not $process.WaitForExit(180000)) {
    $process.Kill($true)
    throw "${What}: still running after three minutes (a dialog?)"
  }
  if ($process.ExitCode -ne $ExitCode) { throw "${What}: exit code $($process.ExitCode), not $ExitCode" }
}

# The uninstaller hands over to a copy of itself in the temporary folder and
# ends; the copy is waited for too.
function Invoke-Uninstall([string] $What, [string] $Directory, [string] $Arguments = '/S') {
  Invoke-Setup $What (Join-Path $Directory 'uninstall.exe') $Arguments
  $deadline = (Get-Date).AddMinutes(2)
  do {
    Start-Sleep -Seconds 1
    if ((Get-Date) -gt $deadline) { throw "${What}: the uninstaller is still running" }
  } while (Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like '*\~nsu*' })
}

# --- What an installation leaves ----------------------------------------------

function Get-RegistryLines([string] $Path) {
  $key = $hkcu.OpenSubKey($Path)
  if ($null -eq $key) { return }
  try {
    "key $Path"
    foreach ($name in ($key.GetValueNames() | Sort-Object)) {
      $value = $key.GetValue($name, $null, 'DoNotExpandEnvironmentNames')
      "value $Path [$name] $($key.GetValueKind($name)) = $value"
    }
    foreach ($child in ($key.GetSubKeyNames() | Sort-Object)) { Get-RegistryLines "$Path\$child" }
  }
  finally { $key.Dispose() }
}

# The program's login item, among whatever else the Run key holds.
function Get-RunValueLines {
  $key = $hkcu.OpenSubKey($runKey)
  if ($null -eq $key) { return }
  try {
    $value = $key.GetValue('Pipette', $null, 'DoNotExpandEnvironmentNames')
    if ($null -ne $value) { "value $runKey [Pipette] $($key.GetValueKind('Pipette')) = $value" }
  }
  finally { $key.Dispose() }
}

function Set-RunValue {
  $key = $hkcu.CreateSubKey($runKey)
  try { $key.SetValue('Pipette', "`"$installDir\pipette.exe`" --hidden") }
  finally { $key.Dispose() }
}

function Get-FileLines([string] $Directory) {
  if (-not (Test-Path -LiteralPath $Directory)) { return }
  "folder $Directory"
  Get-ChildItem -LiteralPath $Directory -Recurse -Force |
    ForEach-Object { "file $($_.FullName.Substring($Directory.Length + 1))" } |
    Sort-Object
}

$shell = New-Object -ComObject WScript.Shell
$explorer = New-Object -ComObject Shell.Application

function Get-ShortcutLines {
  $links = Get-ChildItem -LiteralPath $shortcutFolders -Recurse -Force -Filter '*Pipette*.lnk' | Sort-Object FullName
  foreach ($file in $links) {
    $link = $shell.CreateShortcut($file.FullName)
    $appId = $explorer.NameSpace($file.DirectoryName).ParseName($file.Name).ExtendedProperty('System.AppUserModel.ID')
    "shortcut $($file.FullName) target=[$($link.TargetPath)] arguments=[$($link.Arguments)] " +
    "folder=[$($link.WorkingDirectory)] icon=[$($link.IconLocation)] window=$($link.WindowStyle) " +
    "hotkey=[$($link.Hotkey)] description=[$($link.Description)] id=[$appId]"
  }
}

function Get-State([string] $Directory = $installDir) {
  'state'
  Get-RegistryLines $uninstallKey
  Get-RegistryLines $publisherKey
  Get-RegistryLines $v04Key
  Get-RunValueLines
  Get-FileLines $Directory
  Get-ShortcutLines
}

# Without the two values that differ from one build to another.
function Get-Comparable([string[]] $State) {
  $State -replace '(\[DisplayVersion\] String) = .*', '$1 = <version>' -replace '(\[EstimatedSize\] DWord) = .*', '$1 = <size>'
}

function Assert-Same([string] $What, [string[]] $Expected, [string[]] $Actual) {
  $differences = @(Compare-Object -ReferenceObject @(Get-Comparable $Expected) -DifferenceObject @(Get-Comparable $Actual) -CaseSensitive)
  if ($differences.Count -eq 0) {
    Write-Host "ok   ${What}: as 0.7.0 leaves it ($($Actual.Count) lines)"
    return
  }
  Write-Host "::error::${What}: what is left differs from what 0.7.0 leaves"
  foreach ($difference in $differences) {
    $side = if ($difference.SideIndicator -eq '<=') { 'only with 0.7.0     ' } else { 'only with this build' }
    Write-Host "$side  $($difference.InputObject)"
  }
  Write-Host '--- all of it with 0.7.0'
  $Expected | ForEach-Object { Write-Host "  $_" }
  Write-Host '--- all of it with this build'
  $Actual | ForEach-Object { Write-Host "  $_" }
  throw "${What}: the state differs"
}

function Assert-Installed([string] $What, [string] $Wanted, [string] $Directory = $installDir) {
  $key = $hkcu.OpenSubKey($uninstallKey)
  Assert-That ($null -ne $key) "${What}: Pipette is among the installed apps"
  try {
    Assert-That ($key.GetValue('DisplayVersion') -ceq $Wanted) "${What}: DisplayVersion is $Wanted"
    Assert-That ([int] $key.GetValue('EstimatedSize') -gt 1024) "${What}: EstimatedSize is $($key.GetValue('EstimatedSize')) KiB"
  }
  finally { $key.Dispose() }
  $found = (Get-Item -LiteralPath (Join-Path $Directory 'pipette.exe')).VersionInfo.ProductVersion
  Assert-That ($found -ceq $Wanted) "${What}: pipette.exe is version $Wanted (found $found)"
}

function Assert-Data([string] $What) {
  foreach ($folder in $dataFolders) {
    $names = @(Get-ChildItem -LiteralPath $folder -Recurse -Force | ForEach-Object Name) -join ','
    $text = Get-Content -LiteralPath (Join-Path $folder 'installer-test.txt') -Raw
    Assert-That ($names -ceq 'installer-test.txt' -and $text -ceq 'kept') "${What}: $folder is untouched"
  }
}

# --- A clean user --------------------------------------------------------------

function Stop-Programs {
  $running = @(Get-Process -Name 'stand-in', 'pipette', 'pipette-mcp' -ErrorAction SilentlyContinue)
  if ($running.Count -eq 0) { return }
  $running | Stop-Process -Force
  $running | Wait-Process -Timeout 30 -ErrorAction SilentlyContinue
}

function Reset-User {
  Stop-Programs
  foreach ($path in $uninstallKey, $publisherKey, $v04Key) { $hkcu.DeleteSubKeyTree($path, $false) }
  $key = $hkcu.OpenSubKey($runKey, $true)
  if ($null -ne $key) {
    $key.DeleteValue('Pipette', $false)
    $key.Dispose()
  }
  $paths = @($installDir, $chosenDir, $v04Dir) + ($shortcutFolders | ForEach-Object { Join-Path $_ 'Pipette.lnk' })
  foreach ($path in $paths) {
    if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
  }
  if (Test-Path -LiteralPath $standInLog) { Remove-Item -LiteralPath $standInLog }
  if (Test-Path -LiteralPath $keepV04) { Remove-Item -LiteralPath $keepV04 }
}

# Runs $Steps for a clean user twice, handing it the 0.7.0 installer and then
# this build's, and compares the states it returns.
function Compare-Runs([string] $What, [scriptblock] $Steps) {
  Write-Host "== $What"
  Reset-User
  $expected = @(& $Steps $old)
  Reset-User
  $actual = @(& $Steps $Installer)
  Assert-Same $What $expected $actual
  Assert-Data $What
}

# --- The stand-in ---------------------------------------------------------------

$standIn = Join-Path $work 'stand-in.exe'
$standInLog = Join-Path $work 'stand-in.log'
# While it is there, the stand-in of the 0.4 uninstaller removes nothing.
$keepV04 = Join-Path $work 'keep-v04'

$source = @'
using System;
using System.IO;
using System.Threading;
using Microsoft.Win32;

static class StandIn
{
    static void Main()
    {
        File.AppendAllText(@"@LOG@", Environment.CommandLine + "\r\n");
        // The copy the installer makes of the 0.4 uninstaller.
        if (Path.GetFileName(System.Reflection.Assembly.GetExecutingAssembly().Location) == "pipette-0.4-uninstaller.exe")
        {
            if (!File.Exists(@"@KEEP@")) Registry.CurrentUser.DeleteSubKeyTree(@"@V04KEY@", false);
            return;
        }
        Thread.Sleep(600000);
    }
}
'@
$sourceFile = Join-Path $work 'stand-in.cs'
$source.Replace('@LOG@', $standInLog).Replace('@KEEP@', $keepV04).Replace('@V04KEY@', $v04Key) |
  Set-Content -LiteralPath $sourceFile
& (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe') /nologo /target:winexe "/out:$standIn" $sourceFile
if ($LASTEXITCODE -ne 0) { throw 'the stand-in did not compile' }

function Get-StartLines {
  if (Test-Path -LiteralPath $standInLog) { Get-Content -LiteralPath $standInLog }
}

# Has Windows start the stand-in whenever pipette.exe is started, so that what
# an installer starts, and with which command line, is written down.
function Enable-StandIn {
  New-Item -Path $ifeo -Force | Out-Null
  Set-ItemProperty -LiteralPath $ifeo -Name Debugger -Value "`"$standIn`""
}

function Disable-StandIn {
  if (Test-Path -LiteralPath $ifeo) { Remove-Item -LiteralPath $ifeo -Recurse -Force }
}

# Runs $Setup as the in-app update does (pipette-update, install/nsis.rs), and
# returns the command lines the program was started with.
function Invoke-InAppUpdate([string] $Setup, [string] $AppArguments) {
  if (Test-Path -LiteralPath $standInLog) { Remove-Item -LiteralPath $standInLog }
  Enable-StandIn
  try {
    Invoke-Setup 'in-app update' $Setup "/P /UPDATE /R /ARGS $AppArguments"
    $deadline = (Get-Date).AddSeconds(30)
    while (-not (Test-Path -LiteralPath $standInLog) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
    Start-Sleep -Seconds 2
    $started = @(Get-StartLines)
    if ($Setup -eq $Installer) {
      # The stand-in stays for ten minutes: it still runs unless the
      # installer waited for it.
      $running = @(Get-Process -Name 'stand-in' -ErrorAction SilentlyContinue)
      Assert-That ($running.Count -eq 1) 'the installer ends while the program it started runs'
    }
    return $started
  }
  finally {
    Disable-StandIn
    Stop-Programs
  }
}

# What follows the program in a command line the stand-in wrote down.
function Get-PassedArguments([string] $Line, [string] $Directory) {
  $program = "`"$Directory\pipette.exe`""
  $at = $Line.IndexOf($program, [StringComparison]::OrdinalIgnoreCase)
  if ($at -lt 0) { throw "started another program than ${program}: $Line" }
  $Line.Substring($at + $program.Length).Trim()
}

# Quoting as pipette-update writes it: a space, a slash, a plain path.
$appArguments = '--hidden "a b" "/x" C:\dir\file'
$startedBy = @{}

function Assert-Started([string] $Setup, [string[]] $Lines, [string] $Directory = $installDir) {
  $startedBy[$Setup] = @($Lines | ForEach-Object { Get-PassedArguments $_ $Directory })
  if ($Setup -ne $Installer) { return }
  Assert-That ($Lines.Count -eq 1) "the update starts the program once (got $($Lines.Count))"
  $passed = $startedBy[$Setup][0]
  Assert-That ($passed -ceq $appArguments) "the arguments after /ARGS reach the program: [$passed]"
}

# --- The checks ------------------------------------------------------------------

foreach ($path in @($installDir) + $dataFolders) {
  if (Test-Path -LiteralPath $path) { throw "$path is there already: this runs for a user without Pipette" }
}
if ($null -ne $hkcu.OpenSubKey($uninstallKey)) { throw 'Pipette is installed already' }

foreach ($folder in $dataFolders) {
  New-Item -ItemType Directory -Path $folder | Out-Null
  Set-Content -LiteralPath (Join-Path $folder 'installer-test.txt') -Value 'kept' -NoNewline
}

Invoke-WebRequest -Uri "https://github.com/darakuneko/pipette-desktop/releases/download/v$oldVersion/Pipette-win-x64.exe" `
  -OutFile $old -MaximumRetryCount 5 -RetryIntervalSec 10
Assert-That ((Get-FileHash -LiteralPath $old -Algorithm SHA256).Hash -eq $oldHash) "the download is the published $oldVersion installer"

$versionOf = @{ $old = $oldVersion; $Installer = $Version }

Write-Host '== version information of the installer'
$oldInfo = (Get-Item -LiteralPath $old).VersionInfo
$newInfo = (Get-Item -LiteralPath $Installer).VersionInfo
foreach ($name in 'ProductName', 'FileDescription', 'LegalCopyright', 'CompanyName', 'Language') {
  Assert-That ($newInfo.$name -ceq $oldInfo.$name) "$name is [$($newInfo.$name)]"
}
Assert-That ($newInfo.FileVersion -ceq $Version) "FileVersion is $Version (found $($newInfo.FileVersion))"
Assert-That ($newInfo.ProductVersion -ceq $Version) "ProductVersion is $Version (found $($newInfo.ProductVersion))"

Write-Host '== the order of versions'
$command = Get-Command makensis.exe -ErrorAction SilentlyContinue
$makensis = if ($command) { $command.Source } else { Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe' }
$semverTest = Join-Path $work 'semver-test.exe'
& $makensis -V2 -INPUTCHARSET UTF8 "-DOUTFILE=$semverTest" (Join-Path $repo 'crates\pipette-ui\packaging\windows\semver-test.nsi')
if ($LASTEXITCODE -ne 0) { throw 'semver-test.nsi did not compile' }
try { Invoke-Setup 'version order' $semverTest '/S' }
catch {
  Get-Content -LiteralPath (Join-Path $work 'semver-test.log') -ErrorAction SilentlyContinue | Write-Host
  throw
}
Write-Host 'ok   every pair of versions compares as expected'

try {
  $programHash = @{}
  Compare-Runs 'silent installation' {
    param($setup)
    Invoke-Setup 'install' $setup '/S'
    Assert-Installed 'install' $versionOf[$setup]
    $programHash[$setup] = (Get-FileHash -LiteralPath (Join-Path $installDir 'pipette.exe')).Hash
    $state = @(Get-State)
    # What the comparison rests on is there to be compared.
    $shortcuts = @($state -match '^shortcut .* id=\[app\.pipette\.desktop\]$')
    Assert-That ($shortcuts.Count -eq 2) 'a Start menu and a desktop shortcut with the application id'
    $state
  }
  Assert-That ($programHash[$old] -ne $programHash[$Installer]) 'this build installs a pipette.exe of its own'

  Compare-Runs 'silent installation without shortcuts' {
    param($setup)
    Invoke-Setup 'install' $setup '/S /NS'
    Get-State
  }

  Compare-Runs 'uninstallation' {
    param($setup)
    Invoke-Setup 'install' $setup '/S'
    Set-RunValue
    Invoke-Uninstall 'uninstall' $installDir
    Assert-That (-not (Test-Path -LiteralPath $installDir)) 'the folder is removed'
    Assert-That (@(Get-RunValueLines).Count -eq 0) 'the login item is removed'
    Get-State
  }

  Compare-Runs 'uninstallation as part of an update' {
    param($setup)
    Invoke-Setup 'install' $setup '/S'
    Set-RunValue
    Invoke-Uninstall 'uninstall' $installDir '/S /UPDATE'
    Assert-That (@(Get-RunValueLines).Count -eq 1) 'the login item is kept'
    Get-State
  }

  Compare-Runs 'in-app update of 0.7.0' {
    param($setup)
    Invoke-Setup 'install 0.7.0' $old '/S'
    Set-RunValue
    $lines = @(Invoke-InAppUpdate $setup $appArguments)
    Assert-Started $setup $lines
    Assert-Installed 'update' $versionOf[$setup]
    Assert-That (@(Get-RunValueLines).Count -eq 1) 'the login item is kept'
    Get-State
  }
  # Run with all rights, as on a runner, 0.7.0's installer starts the program
  # through the desktop shell's user, and may start nothing.
  if ($startedBy[$old].Count -gt 0) {
    Assert-That ($startedBy[$old][0] -ceq $startedBy[$Installer][0]) "0.7.0 passes the same arguments: [$($startedBy[$old][0])]"
  }
  else {
    Write-Host 'note 0.7.0 started no program here; its arguments are not compared'
  }

  Compare-Runs 'silent installation over an update' {
    param($setup)
    Invoke-Setup 'install 0.7.0' $old '/S'
    Set-RunValue
    $null = Invoke-InAppUpdate $setup $appArguments
    Invoke-Setup 'install over it' $setup '/S'
    Assert-Installed 'install over it' $versionOf[$setup]
    Get-State
  }

  Compare-Runs 'silent installation over 0.7.0' {
    param($setup)
    Invoke-Setup 'install 0.7.0' $old '/S'
    Set-RunValue
    Enable-StandIn
    try {
      Invoke-Setup 'install over it' $setup '/S'
      Start-Sleep -Seconds 5
      Assert-That (@(Get-StartLines).Count -eq 0) 'without /R the program is not started'
    }
    finally { Disable-StandIn }
    Assert-Installed 'install over it' $versionOf[$setup]
    Get-State
  }

  Compare-Runs 'update into a folder chosen before' {
    param($setup)
    Invoke-Setup 'install 0.7.0' $old "/S /D=$chosenDir"
    $lines = @(Invoke-InAppUpdate $setup $appArguments)
    Assert-Started $setup $lines $chosenDir
    Assert-Installed 'update' $versionOf[$setup] $chosenDir
    Assert-That (-not (Test-Path -LiteralPath $installDir)) 'nothing is put into the default folder'
    Get-State $chosenDir
  }

  # A passive installation runs the page about the installation that is there:
  # the same version is uninstalled first, which removes the login item.
  Compare-Runs 'passive installation over the same version' {
    param($setup)
    Invoke-Setup 'install' $setup '/S'
    Set-RunValue
    Invoke-Setup 'install again' $setup '/P'
    Assert-That (@(Get-RunValueLines).Count -eq 0) 'the same version was uninstalled first'
    Get-State
  }

  # Over 0.7.0 a newer version is an upgrade, which uninstalls nothing.
  Write-Host '== passive installation over 0.7.0'
  $states = @{}
  foreach ($setup in $old, $Installer) {
    Reset-User
    Invoke-Setup 'install 0.7.0' $old '/S'
    Set-RunValue
    $runLine = @(Get-RunValueLines)
    Invoke-Setup 'install over it' $setup '/P'
    Assert-Installed 'install over it' $versionOf[$setup]
    $states[$setup] = @(Get-State)
  }
  $expected = $states[$old]
  if ($Version -ne $oldVersion) { $expected += $runLine }
  Assert-Same 'passive installation over 0.7.0' $expected $states[$Installer]
  Assert-Data 'passive installation over 0.7.0'

  Compare-Runs 'installation over a running program' {
    param($setup)
    Invoke-Setup 'install 0.7.0' $old '/S'
    Copy-Item -LiteralPath $standIn -Destination (Join-Path $installDir 'pipette.exe') -Force
    $running = Start-Process -FilePath (Join-Path $installDir 'pipette.exe') -PassThru
    $null = $running.Handle
    Start-Sleep -Seconds 3
    Invoke-Setup 'install over it' $setup '/S'
    Assert-That ($running.WaitForExit(10000)) 'the running program is closed'
    Assert-Installed 'install over it' $versionOf[$setup]
    Get-State
  }

  Compare-Runs 'uninstallation of a running program' {
    param($setup)
    Invoke-Setup 'install' $setup '/S'
    Copy-Item -LiteralPath $standIn -Destination (Join-Path $installDir 'pipette.exe') -Force
    $running = Start-Process -FilePath (Join-Path $installDir 'pipette.exe') -PassThru
    $null = $running.Handle
    Start-Sleep -Seconds 3
    Invoke-Uninstall 'uninstall' $installDir
    Assert-That ($running.WaitForExit(10000)) 'the running program is closed'
    Get-State
  }

  # 0.7.0 leaves the old program there, so only this build is looked at.
  Write-Host '== an MCP client keeps the server running'
  Reset-User
  Invoke-Setup 'install' $Installer '/S'
  $server = Join-Path $installDir 'pipette-mcp.exe'
  $wanted = (Get-FileHash -LiteralPath $server).Hash
  foreach ($step in 'install over it', 'uninstall') {
    Copy-Item -LiteralPath $standIn -Destination $server -Force
    $running = Start-Process -FilePath $server -PassThru
    $null = $running.Handle
    Start-Sleep -Seconds 3
    if ($step -eq 'uninstall') {
      Invoke-Uninstall $step $installDir
      Assert-That (-not (Test-Path -LiteralPath $installDir)) "${step}: the folder is gone"
    }
    else {
      Invoke-Setup $step $Installer '/S'
      Assert-That ((Get-FileHash -LiteralPath $server).Hash -ceq $wanted) "${step}: the server is this build's"
    }
    Assert-That (-not $running.HasExited) "${step}: the running server goes on"
    Stop-Programs
  }
  Assert-Data 'an MCP client keeps the server running'

  # The stand-in plays the 0.4 program and its uninstaller.
  function Add-V04 {
    New-Item -ItemType Directory -Force -Path $v04Dir | Out-Null
    Copy-Item -LiteralPath $standIn -Destination (Join-Path $v04Dir 'Pipette.exe')
    Copy-Item -LiteralPath $standIn -Destination (Join-Path $v04Dir 'Uninstall Pipette.exe')
    $key = $hkcu.CreateSubKey($v04Key)
    try { $key.SetValue('UninstallString', "`"$v04Dir\Uninstall Pipette.exe`" /currentuser") }
    finally { $key.Dispose() }
  }

  Compare-Runs 'installation over 0.4' {
    param($setup)
    Add-V04
    Invoke-Setup 'install' $setup '/S'
    $lines = @(Get-StartLines)
    Assert-That ($lines.Count -eq 1 -and $lines[0].EndsWith(" /S /currentuser _?=$v04Dir")) "the 0.4 uninstaller ran: $lines"
    Assert-That ($null -eq $hkcu.OpenSubKey($v04Key)) 'the 0.4 entry is gone'
    Get-State
  }

  Compare-Runs 'installation over a 0.4 that stays' {
    param($setup)
    Add-V04
    New-Item -ItemType File -Path $keepV04 | Out-Null
    Invoke-Setup 'install' $setup '/S' -ExitCode 2
    if ($setup -eq $old -and (Test-Path -LiteralPath $installDir)) {
      # 0.7.0 leaves the folder it made, empty.
      Assert-That (-not (Get-ChildItem -LiteralPath $installDir -Force)) 'nothing is in the folder'
      Remove-Item -LiteralPath $installDir
    }
    Assert-That (-not (Test-Path -LiteralPath $installDir)) 'nothing is installed'
    Get-State
  }
}
finally {
  Disable-StandIn
  Stop-Programs
}

Write-Host 'The installer leaves what 0.7.0 leaves.'
